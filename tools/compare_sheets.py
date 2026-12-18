"""Compares the visible cells with LibreOffice. Masks the content: it only shows its shape.
Usage: compare_sheets.py target/release/examples/volcar FILE.xlsx...
With RECALCULAR=1 LibreOffice recalculates every formula."""
import sys,os,csv,subprocess,tempfile,glob,html.parser,re,collections
csv.field_size_limit(10**9)
BIN=sys.argv[1]
if os.path.basename(BIN)!='volcar': sys.exit('BINARY must be target/release/examples/volcar')
tot=dif=0
def forma(s): return re.sub(r'[^\W\d_]','a',re.sub(r'\d','9',s))[:40]
def lee(p):
    with open(p,encoding='utf-8',newline='') as f: return [[c.strip() for c in r] for r in csv.reader(f)]
class T(html.parser.HTMLParser):
    def __init__(s): super().__init__(); s.t=[]; s.d=None; s.f=-1
    def handle_starttag(s,n,a):
        a=dict(a)
        if n=='table': s.t.append({}); s.f=-1
        elif n=='tr': s.f+=1; s.c=0
        elif n=='td' and s.t:
            g=s.t[-1]
            while (s.f,s.c) in g: s.c+=1
            w,h=int(a.get('colspan',1)),int(a.get('rowspan',1))
            for i in range(h):
                for j in range(w): g[s.f+i,s.c+j]=''
            s.p=(s.f,s.c); s.d=''; s.c+=w
        elif n=='br' and s.d is not None: s.d+=' '
    def handle_endtag(s,n):
        if n=='td' and s.d is not None: s.t[-1][s.p]=s.d; s.d=None
    def handle_data(s,d):
        if s.d is not None: s.d+=d
def tablas(p):
    x=T(); x.feed(open(p,encoding='utf-8').read()); o=[]
    for g in x.t:
        if not g: o.append([]); continue
        F=max(k[0] for k in g)+1; C=max(k[1] for k in g)+1
        o.append([[g.get((f,c),'').strip() for c in range(C)] for f in range(F)])
    return o
with tempfile.TemporaryDirectory() as t:
    if os.environ.get('RECALCULAR'):
        os.makedirs(t+'/perfil/user')
        open(t+'/perfil/user/registrymodifications.xcu','w').write('<?xml version="1.0" encoding="UTF-8"?><oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><item oor:path="/org.openoffice.Office.Calc/Formula/Load"><prop oor:name="OOXMLRecalcMode" oor:op="fuse"><value>0</value></prop></item></oor:items>')
    for k,p in enumerate(sys.argv[2:]):
        a,b=f'{t}/a{k}',f'{t}/b{k}'; os.makedirs(a); os.makedirs(b)
        r=subprocess.run([BIN,p,a],capture_output=True,text=True); print(f'#{k}',r.stderr.strip())
        os.symlink(os.path.abspath(p),f'{t}/l{k}.xlsx')
        subprocess.run(['soffice',f'-env:UserInstallation=file://{t}/perfil','--headless','--convert-to','html:HTML (StarCalc)','--outdir',b,f'{t}/l{k}.xlsx'],capture_output=True,env={**os.environ,'LC_ALL':'es_ES.UTF-8'})
        ls=tablas(b+f'/l{k}.html')
        C=collections.Counter; nt=lambda v:' '.join(v.split())
        x=C(nt(c) for q in glob.glob(a+'/*.csv') for r in lee(q) for c in r); y=C(nt(c) for q in ls for r in q for c in r)
        del x[''],y['']
        solo_x,solo_y=x-y,y-x; n=sum(x.values()); m=sum(solo_x.values()); tot+=n; dif+=m
        g=lambda d:collections.Counter(forma(k) for k in d.elements()).most_common(10)
        print(f'  {n} cells, {m} only ours',g(solo_x),'| only LO',g(solo_y))
print('TOTAL',tot,'different',dif)
