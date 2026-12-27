//! The address and the greeting of a letter, with the columns of the data that look like it by their name.
use super::*;
use document::edit::{Editor, Selection};

/// What a column holds, with how it is called in the languages of the program, without accents or spaces.
const TITLE: &[&str] = &["tratamiento", "titulo", "title", "salutation", "tractament", "anrede", "civilite", "titolo", "aanhef", "tratamento"];
const FIRST: &[&str] = &["nombre", "nombrecompleto", "nombreyapellidos", "name", "firstname", "fullname", "nom", "nomicognoms", "vorname", "prenom", "nome", "izena", "voornaam", "naam", "imie", "nomecompleto", "contacto", "contact"];
const LAST: &[&str] = &["apellidos", "apellido", "lastname", "surname", "familyname", "cognoms", "cognom", "nachname", "nomdefamille", "cognome", "sobrenome", "apelidos", "apelido", "achternaam", "nazwisko", "abizenak"];
const COMPANY: &[&str] = &["empresa", "company", "companyname", "firma", "societe", "azienda", "societa", "bedrijf", "enpresa", "organizacion", "organization"];
const STREET: &[&str] = &["direccion", "domicilio", "calle", "address", "address1", "street", "adreca", "carrer", "adresse", "strasse", "rue", "indirizzo", "via", "adres", "straat", "ulica", "endereco", "enderezo", "morada", "rua", "helbidea", "kalea"];
const STREET_2: &[&str] = &["direccion2", "address2", "adreca2", "adresse2", "indirizzo2", "adres2", "endereco2", "enderezo2"];
const CODE: &[&str] = &["cp", "codigopostal", "codpostal", "postalcode", "postcode", "zip", "zipcode", "codipostal", "plz", "postleitzahl", "codepostal", "cap", "kodpocztowy", "cep", "postakodea"];
const TOWN: &[&str] = &["ciudad", "poblacion", "localidad", "municipio", "city", "town", "ciutat", "poblacio", "stadt", "ort", "ville", "citta", "stad", "plaats", "miasto", "cidade", "localidade", "hiria", "herria"];
const REGION: &[&str] = &["provincia", "state", "province", "region", "bundesland", "estado", "distrito", "probintzia", "wojewodztwo"];
const COUNTRY: &[&str] = &["pais", "country", "land", "pays", "paese", "kraj", "herrialdea"];

/// The name of a column as those above.
fn plain(s: &str) -> String {
    let base = |c: char| match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        _ => c,
    };
    s.replace('ß', "ss").chars().take(60).flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).map(base).collect()
}
/// The first column with one of these names, the first name that is there deciding.
fn column(fields: &[String], names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| fields.iter().take(200).find(|f| plain(f) == *n)).cloned()
}
/// The name of the person: in French the surname is `nom`, which elsewhere is the first name.
fn person(fields: &[String]) -> Vec<String> {
    let first = column(fields, &["prenom"]).or_else(|| column(fields, FIRST));
    let last = column(fields, LAST).or_else(|| column(fields, &["prenom"]).and_then(|_| column(fields, &["nom"])));
    [column(fields, TITLE), first, last].into_iter().flatten().collect()
}
fn address(fields: &[String]) -> Vec<Vec<String>> {
    let one = |n: &[&str]| column(fields, n).into_iter().collect::<Vec<_>>();
    let town = [CODE, TOWN, REGION].into_iter().filter_map(|n| column(fields, n)).collect();
    [person(fields), one(COMPANY), one(STREET), one(STREET_2), town, one(COUNTRY)].into_iter().filter(|l| !l.is_empty()).collect()
}
fn put(e: &mut Editor, mut s: Selection, names: &[String]) -> Result<Selection, String> {
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            s = e.write(s, " ", &[])?;
        }
        s = e.insert_merge_field(s, n)?;
    }
    Ok(s)
}

impl App {
    /// The address with the fields of the data chosen for this document, as a label or an envelope
    /// has it written; empty without data, or if its columns do not say which is which.
    pub(in crate::ui) fn merge_address(&self) -> String {
        let lines = address(&self.merge_names());
        if lines.len() < 2 {
            return String::new();
        }
        lines.iter().map(|l| l.iter().map(|n| format!("«{n}»")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
    }
    /// Puts the address, or with `greeting` how a letter starts, at the cursor.
    pub(super) fn merge_block(&mut self, greeting: bool) {
        let Some(fields) = self.merge.as_ref().and_then(|p| p.data.as_ref()).map(|d| d.fields.clone()) else { return };
        let lines = if greeting { vec![person(&fields)] } else { address(&fields) };
        if lines.iter().all(Vec::is_empty) || !greeting && lines.len() < 2 {
            return self.notify("Las columnas de los datos no dicen cuál es cada una: pon los campos de uno en uno");
        }
        // «Estimado/a », the name and what goes after it.
        let around = trf!("Estimado/a {}:", "\u{1}");
        let (before, after) = if greeting { around.split_once('\u{1}').unwrap_or((around.as_str(), "")) } else { ("", "") };
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let mut s = if before.is_empty() { s } else { e.write(s, before, &[])? };
                for (i, l) in lines.iter().enumerate() {
                    if i > 0 {
                        s = e.write(s, "\n", &[])?;
                    }
                    s = put(e, s, l)?;
                }
                if after.is_empty() { Ok(s) } else { e.write(s, after, &[]) }
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_columns_of_an_address() {
        let f = |s: &str| s.split(';').map(String::from).collect::<Vec<_>>();
        assert_eq!(address(&f("Tel;Población;Nombre;C.P.;Apellidos;Dirección;País")), [f("Nombre;Apellidos"), f("Dirección"), f("C.P.;Población"), f("País")]);
        assert_eq!(address(&f("First Name;Last Name;Company Name;Address 1;Address 2;City;State;ZIP Code")), [f("First Name;Last Name"), f("Company Name"), f("Address 1"), f("Address 2"), f("ZIP Code;City;State")]);
        assert_eq!(person(&f("Civilité;Nom;Prénom")), f("Civilité;Prénom;Nom"));
        assert_eq!(person(&f("Nom;Adreça")), f("Nom"));
        assert!(address(&f("a;b")).is_empty());
    }
}
