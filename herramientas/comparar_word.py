"""Compara páginas y palabras con LibreOffice. No enseña el contenido, solo recuentos."""
import sys,os,subprocess,tempfile,re,collections,shutil
BIN=sys.argv[1]
if os.path.basename(BIN)!='pintar': sys.exit('BINARIO debe ser target/release/examples/pintar')
SAL=os.environ.get('SALIDA')
pal=lambda s:collections.Counter(re.findall(r'\w+',s.replace('\u00ad','').lower()))
with tempfile.TemporaryDirectory() as t:
    for k,p in enumerate(sys.argv[2:]):
        d=f'{SAL or t}/{k}'; os.makedirs(d,exist_ok=True)
        r=subprocess.run([BIN,p,d,'1'],capture_output=True,text=True); print(f'#{k}',r.stdout.strip(),r.stderr.strip()[-300:])
        if r.returncode: continue
        os.symlink(os.path.abspath(p),f'{t}/l{k}.docx')
        subprocess.run(['soffice',f'-env:UserInstallation=file://{t}/perfil','--headless','--convert-to','pdf','--outdir',d,f'{t}/l{k}.docx'],capture_output=True)
        pdf=f'{d}/l{k}.pdf'
        lo=subprocess.run(['pdftotext','-layout',pdf,'-'],capture_output=True,text=True).stdout
        n=lo.count('\f'); a=pal(open(d+'/texto.txt').read()); b=pal(lo)
        f=b-a; s=a-b
        print(f'  LO {n} páginas | {sum(a.values())} palabras, faltan {sum(f.values())}, sobran {sum(s.values())}')
        if SAL: subprocess.run(['pdftoppm','-r','72','-png',pdf,d+'/lo'])
