"""Breaks valid files and checks that the viewer does not crash, hang or run out of memory.
Usage: corrupt_files.py BINARY CASES SEED FILE...   (PDF=1 tests PDF export instead)"""
import sys,random,zipfile,io,re,subprocess,os,tempfile,resource,collections
from concurrent.futures import ThreadPoolExecutor
B,N,SEM=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); F=sys.argv[4:]
RAROS=['-1','0','1','99999999999999999999','-2147483648','4294967295','65536','NaN','1e308','','abc','XFD1048576','A0','\u00f1','1048577','0.0000001']
def partes(f):
    with zipfile.ZipFile(f) as z: return {n:z.read(n) for n in z.namelist()}
P={f:partes(f) for f in F}
def mutar(f,r):
    p=dict(P[f]); k=r.random()
    if k<.12:
        b=bytearray(open(f,'rb').read())
        for _ in range(r.randint(1,20)): b[r.randrange(len(b))]=r.randrange(256)
        return bytes(b[:r.randrange(len(b))] if r.random()<.3 else b)
    xs=[n for n in p if n.endswith(('.xml','.rels'))]
    for _ in range(r.randint(1,4)):
        n=r.choice(xs); s=p[n].decode('utf8','replace')
        for _ in range(r.randint(1,12)):
            q=r.random()
            if q<.5:
                m=[x for x in re.finditer(r'="([^"]*)"',s[:400000])]
                if m: x=r.choice(m); s=s[:x.start(1)]+r.choice(RAROS)+s[x.end(1):]
            elif q<.65:
                m=list(re.finditer(r'<[^>]+>',s[:400000]))
                if m: x=r.choice(m); s=s[:x.start()]+s[x.end():]
            elif q<.8:
                m=list(re.finditer(r'<[^>]+>',s[:400000]))
                if len(m)>2:
                    a,b=sorted((r.choice(m).start(),r.choice(m).end())); t=s[a:b][:50000]; s=s[:b]+t*r.randint(1,3)+s[b:]
            elif q<.9:
                i=r.randrange(len(s)+1); s=s[:i]
            else:
                m=list(re.finditer(r'>([^<]+)<',s[:400000]))
                if m: x=r.choice(m); s=s[:x.start(1)]+r.choice(RAROS)+s[x.end(1):]
        p[n]=s.encode()
    if r.random()<.1: p.pop(r.choice(list(p)))
    o=io.BytesIO()
    with zipfile.ZipFile(o,'w',zipfile.ZIP_STORED) as z:
        for n,b in p.items(): z.writestr(n,b)
    return o.getvalue()
D=tempfile.mkdtemp(prefix='oficina-fuzz-')
def lim(): resource.setrlimit(resource.RLIMIT_AS,(4<<30,4<<30))
def uno(i):
    r=random.Random(f'{SEM}-{i}'); f=r.choice(F); q=f'{D}/{i}{os.path.splitext(f)[1]}'
    open(q,'wb').write(mutar(f,r))
    try:
        # With PDF=1 export is tested instead of drawing.
        o=['--pdf',q,f'{D}/{i}.png'] if os.environ.get('PDF') else ['--screenshot',q,f'{D}/{i}.png','--scroll',str(r.choice([0,500,50000])),'--zoom',r.choice(['1','0.3','3'])]
        x=subprocess.run([B,*o],capture_output=True,text=True,timeout=20,preexec_fn=lim)
        e=x.stderr
        m=re.search(r"panicked at ([^\n]+)\n([^\n]*)",e)
        res=('PANIC '+m[1]+' '+m[2][:90]) if m else ('error' if x.returncode==1 and e.startswith('rustyoffice: ') and os.environ.get('PDF') else f'EXIT {x.returncode} {e[-200:]}' if x.returncode else ('error' if 'error:' in x.stdout else 'ok'))
    except subprocess.TimeoutExpired: res='HUNG'
    if os.path.exists(f'{D}/{i}.png'): os.unlink(f'{D}/{i}.png')
    if res in('ok','error'): os.unlink(q)
    return res,q
c=collections.Counter(); ej={}
with ThreadPoolExecutor(10) as ex:
    for res,q in ex.map(uno,range(N)): c[res]+=1; ej.setdefault(res,q)
for k,v in c.most_common(): print(v,k,'' if k in('ok','error') else ej[k])
