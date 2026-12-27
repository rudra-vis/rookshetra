import json,re
import os
S=os.path.dirname(os.path.abspath(__file__)); os.chdir(S)
R=os.path.dirname(os.path.dirname(S))
d=json.load(open(S+'/final.json'))
names=[n for n,_ in d['weights']['mid']]
G=[(0,2304,0),(2304,2352,1),(2352,2364,2),(2364,2372,3),(2372,2379,4),(2379,2386,6),(2386,2389,1),(2389,2391,5),(2391,2394,7),(2394,2502,1),(2502,2604,5),(2604,2634,3),(2634,2642,6),(2642,2654,4),(2654,2663,1),(2663,2665,7)]
size=[0]*8
for a,b,g in G: size[g]+=b-a
assert sum(size)==2665 and G[0][0]==0 and all(x[1]==y[0] for x,y in zip(G,G[1:])), size
print('numbers per group',size)
fin=[l.rstrip('\n').split('\t') for l in open(R+'/crates/coach-core/data/habits/finish.tsv')]
col=fin[0].index('600-700'); facts=[r[1] for r in fin[1:45]]
F={f:[round(float(fin[1+44*k+i][col]),3) for k in range(3)] for i,f in enumerate(facts)}
prev={'threat':['h5','queen'],'trap':['d4','knight'],'won':['e1','king']}
last={'threat':'d1h5','trap':'c6d4','won':'d2e1'}
P=[]
for p in d['positions']:
    white=p['fen'].split()[1]=='w'; s=1 if white else -1
    ms=[]
    for m in p['moves']:
        g=[0]*8
        for i,v,w in m['parts']: g[next(k for a,b,k in G if a<=i<b)]+=v*w
        c=re.match(r'rate ([\d.]+) reply \((\d+), (\d+)\) exact (?:None|Some\(\((\d+), (\d+)\)\))',m['counts'])
        ms.append(dict(s=m['san']+('#' if m['mate_white'] is not None and abs(m['mate_white'])==1 and m['after']==100 and m['grade']=='best' else ''),u=m['uci'],
          cp=None if m['cp_white'] is None else s*m['cp_white'],mt=None if m['mate_white'] is None else s*m['mate_white'],
          b=round(m['before'],2),a=round(m['after'],2),g=m['grade'],k=m['kind'],t=[[names.index(n),v] for n,v in m['tags'] if n!='habit'],
          h=round(m['habit'],5),f=round(m['habit_finish'],5),p=[round(x,4) for x in g],r=float(c[1]),q=[int(c[2]),int(c[3])],e=[int(c[4]),int(c[5])] if c[4] else None,
          x=[[facts.index(n),round(v,4),w] for n,v,w in m['finish'] if n!='habit' or v] if m['finish'] else None))
    P.append(dict(id=p['name'],fen=p['fen'],n=p['number'],last=last[p['name']],prev=prev[p['name']],m=ms))
out=dict(w={k:[round(w,5) for _,w in v] for k,v in d['weights'].items()},names=names,facts=facts,F=F,P=P,size=size)
json.dump(out,open('data.json','w'),separators=(',',':'),ensure_ascii=False)
json.dump({p['name']:{'u':[m['uci'] for m in p['moves']],'c':p['chances']} for p in d['positions']},open('app.json','w'))
import os; print(os.path.getsize('data.json'))
for q in P: print(q['id'],[(m['s'],m['mt']) for m in q['m'] if m['mt'] is not None][:4])
# pieces from the app's own set, in the palette's two inks
svg=open(R+'/ui/public/board/pieces/standard.svg').read().replace('#f5f1ea','#eef2fa')  # palette colours only
sy=''
for k in 'kqbnrp':
    for c in 'wb':
        i=svg.index(f'<g id="{c}{k}"'); j=min([x for x in [svg.find('<g id="',i+5),svg.rindex('</svg>')] if x>0])
        g=svg[i:j].strip(); g=re.sub(r'^<g id="[^"]+"[^>]*>','',g); g=g[:g.rindex('</g>')]
        g=re.sub(r'#000000|#000\b|black','#0b1020',g,flags=re.I); g=re.sub(r'#fff(fff)?\b|white','#eef2fa',g,flags=re.I)
        g=re.sub(r'(\d+\.\d{2})\d+',r'\1',g)
        sy+=f'<symbol id="{c}{k}" viewBox="0 0 40 40">{g}</symbol>'
print('colours in pieces',set(re.findall(r'#[0-9a-fA-F]{3,6}',sy)),len(sy))
open('pieces.txt','w').write('<svg width="0" height="0" style="position:absolute" aria-hidden="true">'+sy+'</svg>')
