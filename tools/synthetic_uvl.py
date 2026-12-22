"""Random feature model in the style of betty: a tree plus three-literal cross-tree clauses,
each satisfied by a planted valid configuration.

usage: synthetic_uvl.py FEATURES CONSTRAINT_RATIO SEED OUT.uvl
"""
import random,sys
n,ctc,seed,out=int(sys.argv[1]),float(sys.argv[2]),int(sys.argv[3]),sys.argv[4]
random.seed(seed); kids={}; nxt=1; q=[0]; i=0
while nxt<n:
    p=q[i]; i+=1; gs=[]
    for _ in range(random.randint(1,3)):
        if nxt>=n: break
        t=random.choice(['mandatory','optional','optional','or','alternative']); k=min(random.randint(1 if t in('mandatory','optional') else 2,5),n-nxt)
        c=list(range(nxt,nxt+k)); nxt+=k; q+=c; gs.append((t,c))
    kids[p]=gs
on={0}; st=[0]
while st:
    for t,c in kids.get(st.pop(),[]):
        s=c if t=='mandatory' else [random.choice(c)] if t=='alternative' else [x for x in c if random.random()<.5]
        if t=='or' and not s: s=[random.choice(c)]
        on|=set(s); st+=s
L=['features']; st=[('f',0,1)]
while st:
    k,x,d=st.pop()
    if k=='f':
        L.append('\t'*d+f'F{x}'); st+=[('g',g,d+1) for g in reversed(kids.get(x,[]))]
    else: L.append('\t'*d+x[0]); st+=[('f',c,d+1) for c in reversed(x[1])]
L.append('constraints')
for _ in range(int(n*ctc)):
    while True:
        a=[(v,random.random()<.5) for v in random.sample(range(1,n),3)]
        if any((v in on)==s for v,s in a): break
    L.append('\t'+' | '.join(('' if s else '!')+f'F{v}' for v,s in a))
open(out,'w').write('\n'.join(L)+'\n')
