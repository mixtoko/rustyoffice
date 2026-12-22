#!/bin/sh
# TEST MATERIAL ONLY: throwaway keys and certificates for the tests of this crate. Nothing here
# identifies anyone or is trusted anywhere. Regenerate with `sh make.sh` (OpenSSL 3 or later);
# the tests do not depend on the exact bytes, only on what each file is.
set -e
cd "$(dirname "$0")"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
days=36500
# A root, an intermediate and an RSA signer under it, like a national CA chain.
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$T/root.key" -out root.pem -days $days \
  -subj "/C=ES/O=RustyOffice Test/CN=RustyOffice Test Root" -sha256 \
  -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign
openssl req -newkey rsa:2048 -nodes -keyout "$T/ca.key" -out "$T/ca.csr" \
  -subj "/C=ES/O=RustyOffice Test/CN=RustyOffice Test Intermediate"
printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\n' > "$T/ca.ext"
openssl x509 -req -in "$T/ca.csr" -CA root.pem -CAkey "$T/root.key" -CAcreateserial -out ca.pem \
  -days $days -sha256 -extfile "$T/ca.ext"
printf 'basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,nonRepudiation\n' > "$T/user.ext"
openssl req -newkey rsa:2048 -nodes -keyout "$T/user.key" -out "$T/user.csr" \
  -subj "/C=ES/serialNumber=IDCES-00000000T/GN=PRUEBA/SN=FICTICIO/CN=FICTICIO PRUEBA - 00000000T"
openssl x509 -req -in "$T/user.csr" -CA ca.pem -CAkey "$T/ca.key" -CAcreateserial -out user.pem \
  -days $days -sha256 -extfile "$T/user.ext"
# The .p12 files of that signer, as different programs export them.
openssl pkcs12 -export -inkey "$T/user.key" -in user.pem -certfile ca.pem -name "Prueba" \
  -passout pass:prueba -out user-aes.p12
openssl pkcs12 -export -legacy -inkey "$T/user.key" -in user.pem -certfile ca.pem -name "Prueba" \
  -passout pass:prueba -out user-legacy.p12
openssl pkcs12 -export -inkey "$T/user.key" -in user.pem -keypbe PBE-SHA1-3DES \
  -certpbe PBE-SHA1-RC2-128 -macalg sha1 -passout pass:prueba -out user-3des-rc2.p12 2>/dev/null \
  || openssl pkcs12 -export -legacy -inkey "$T/user.key" -in user.pem -keypbe PBE-SHA1-3DES \
  -certpbe PBE-SHA1-RC2-128 -macalg sha1 -passout pass:prueba -out user-3des-rc2.p12
openssl pkcs12 -export -inkey "$T/user.key" -in user.pem -certfile ca.pem -pbmac1_pbkdf2 \
  -passout pass:prueba -out user-pbmac1.p12
cp "$T/user.key" user.key
# An EC P-256 signer, self-signed, and an RSA one already expired.
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout "$T/ec.key" \
  -out ec.pem -days $days -subj "/CN=RustyOffice Test EC" -sha256
openssl pkcs12 -export -inkey "$T/ec.key" -in ec.pem -passout pass:prueba -out ec.p12
cp "$T/ec.key" ec.key
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$T/old.key" -out old.pem \
  -subj "/CN=RustyOffice Test Expired" -sha256 -not_before 20000101000000Z -not_after 20010101000000Z
openssl pkcs12 -export -inkey "$T/old.key" -in old.pem -passout pass:prueba -out old.p12
# Chains for the trust tests, under a root of their own, all in trust-cases.pem (each
# certificate is found by its common name): a TLS server certificate, CAs that may not issue
# signing certificates in several ways, and a weak (RSA 1024, SHA-1) signer.
T2=$(mktemp -d)
cases=trust-cases.pem
: > $cases
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$T2/r.key" -out "$T2/r.pem" -days $days \
  -subj "/CN=Trust Cases Root" -sha256 -addext basicConstraints=critical,CA:TRUE \
  -addext keyUsage=critical,keyCertSign,cRLSign 2>/dev/null
cat "$T2/r.pem" >> $cases
# issue NAME ISSUER EXTENSIONS [KEY OPTIONS] [DIGEST]
issue() {
  openssl req -newkey ${4:-rsa:2048} -nodes -keyout "$T2/$1.key" -out "$T2/$1.csr" -subj "/CN=$1" 2>/dev/null
  printf "$3" > "$T2/$1.ext"
  openssl x509 -req -in "$T2/$1.csr" -CA "$T2/$2.pem" -CAkey "$T2/$2.key" -CAcreateserial \
    -out "$T2/$1.pem" -days $days -${5:-sha256} -extfile "$T2/$1.ext" 2>/dev/null
  cat "$T2/$1.pem" >> $cases
}
ca='basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n'
leaf='basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,nonRepudiation\n'
issue tls r 'basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\n'
issue mail r "${leaf}extendedKeyUsage=emailProtection,clientAuth\n"
issue ca-tls r "${ca}extendedKeyUsage=serverAuth\n"
issue under-tls ca-tls "$leaf"
issue ca-nosign r 'basicConstraints=critical,CA:TRUE\nkeyUsage=critical,digitalSignature\n'
issue under-nosign ca-nosign "$leaf"
issue ca-len0 r 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign\n'
issue ca-len1 ca-len0 "$ca"
issue under-len ca-len1 "$leaf"
issue ca-nc r "${ca}nameConstraints=permitted;DNS:example.com\n"
issue under-nc ca-nc "$leaf"
issue weak r "$leaf" rsa:1024 sha1
rm -rf "$T2"
rm -f *.srl
# libreoffice-xmlsec1.odt is not made here: a text document saved by LibreOffice 26.8, signed by
# LibreOffice through UNO with user-aes.p12 imported in an NSS database (in that setup it writes
# the whole signature but leaves the digests and the value empty), and then filled with
#   xmlsec1 --sign --enabled-reference-uris empty,same-doc,local,remote \
#     --privkey-pem user.key,user.pem --id-attr:Id http://uri.etsi.org/01903/v1.3.2#:SignedProperties \
#     --id-attr:Id SignatureProperty --id-attr:Id Signature --node-id ID_... --output ...
# run in the unzipped package: the signature exactly as LibreOffice lays it out.
