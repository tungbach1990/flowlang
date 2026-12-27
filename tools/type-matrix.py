#!/usr/bin/env python3
"""Quét lớp lỗi "flow check sạch mà rustc từ chối": kiểu x ngữ cảnh x cách có giá trị.

Mỗi tổ hợp là một hàm nhỏ. Hàm nào `flowc check` sạch thì gộp vào MỘT chương trình rồi build một lần;
rustc báo lỗi ở hàm nào thì in tổ hợp đó. Thoát 1 nếu còn tổ hợp hỏng.

Chạy: python tools/type-matrix.py <flowc.exe> <thư mục tạm> [-v]   (khoảng 30 s)
Cần FLOW_HOME trỏ về repo. -v in thêm số ca bị checker từ chối theo mã lỗi.
"""
import collections
import glob
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
exe = os.path.abspath(sys.argv[1])
D = os.path.abspath(sys.argv[2]).replace('\\', '/') + '/'
pre='''enum En {
    A,
    B(n: int),
}
record Rc {
    n: int,
    xs: list<int>,
}
'''
T={'int':'1','float':'1.5','bool':'true','string':'"a"','duration':'5ms','datetime':'now()','En':'En.B(2)','Rc':'Rc { n: 1, xs: [1] }','list<int>':'[1, 2]','list<string>':'["a"]','map<string, int>':'{"k": 1}','bytes':'bytes.from_string("a")','option<int>':'some(1)','option<string>':'some("a")','option<En>':'some(En.A)','option<list<int>>':'some([1])','option<Rc>':'some(Rc { n: 1, xs: [1] })','list<option<string>>':'[some("a")]','list<Rc>':'[Rc { n: 1, xs: [1] }]','map<string, list<int>>':'{"k": [1]}','result<int, error>':'ok(1)','result<string, error>':'ok("a")','result<list<int>, error>':'ok([1])','error':None}
# {T}=kieu, {v}=bieu thuc doc
C={
'let':'let y = {v}\n    let z = clone(y)',
'let2':'let y = {v}\n    let z = {v}',
'assign':'var y = {v}\n    y = {v}',
'list':'let y = [{v}]',
'map':'let y = {{"k": {v}}}',
'rec':'let y = W{i} {{ f: {v} }}',
'some':'let y = some({v})',
'push':'var ys: list<{T}> = []\n    list.push(ys, {v})',
'read':'let y = rd{i}({v})\n    let z = rd{i}({v})',
'own':'let y = ow{i}({v})',
'match':'let y = match {v} {{\n        q => 1,\n    }}',
'loop':'for k in [1, 2] {{\n        let y = {v}\n    }}',
'lam':'let y = list.map([1], k => {v})',
'par':'parallel k in [1, 2] limit 2 {{\n        let y = {v}\n    }}',
'eq':'let y = {v} == {v}',
'str':'let y = str({v})',
'try':'try {{\n        let y = {v}\n    }} catch e {{\n        print(e.message)\n    }}',
'clone':'let y = clone({v})\n    let z = clone({v})',
}
def ctx(t):
    c=dict(C)
    if t.startswith('option<'): c['iflet']='if let q = {v} {{\n        let w = q\n    }}'; c['iflet2']='if let q = {v} {{\n        let w = q\n    }}\n    if let q = {v} {{\n        let w = q\n    }}'
    if t.startswith('list<') or t.startswith('result<list'): c['for']='for q in {v} {{\n        let w = q\n    }}'; c['idx']='let y = {v}[0]'
    return c
cases=[]; i=0
for t,lit in T.items():
    if lit is None: continue
    for cn,body in ctx(t).items():
        for mode in ('param','borrow','field','bfield','local'):
            i+=1
            if mode in('field','bfield') and t.startswith('result<'): continue
            v={'param':'p','borrow':'p','field':'p.g','bfield':'p.g','local':'p'}[mode]
            decl=''
            if '{i}' in body or mode in('field','bfield') : pass
            if cn=='rec': decl+=f'record W{i} {{\n    f: {t},\n}}\n'
            if mode in('field','bfield'): decl+=f'record H{i} {{\n    g: {t},\n    o: int,\n}}\n'
            if cn=='read': decl+=f'fn rd{i}(a: {t}) -> int {{\n    return 1\n}}\n'
            if cn=='own': decl+=f'fn ow{i}(a: {t}) -> {t} {{\n    let b = a\n    return b\n}}\n'
            b=body.format(T=t,v=v,i=i)
            ret='-> result<unit, error>'
            if mode=='local': decl+=f'fn c{i}() {ret} {{\n    let p: {t} = {lit}\n    {b}\n    return ok(())\n}}\n'; call=f'c{i}()\n'
            else:
                pt=f'H{i}' if 'field' in mode else t; bw='borrow ' if mode in('borrow','bfield') else ''
                decl+=f'fn c{i}({bw}p: {pt}) {ret} {{\n    {b}\n    return ok(())\n}}\n'
                call=f'c{i}(H{i} {{ g: {lit}, o: 1 }})\n' if 'field' in mode else (f'let a{i}: {t} = {lit}\nc{i}(a{i})\n')
            cases.append((i,t,cn,mode,decl,call))
def chk(c):
    f=D+f'k/{c[0]}.flow'; open(f,'w',encoding='utf8').write(pre+c[4]+c[5]); r=subprocess.run([exe,'check',f],capture_output=True); return r.returncode==0,(r.stderr+r.stdout).decode('utf8','replace')
os.makedirs(D+'k',exist_ok=True)
with ThreadPoolExecutor(16) as ex: res=list(ex.map(chk,cases))
ok=[c for c,r in zip(cases,res) if r[0]]; bad=[(c,r[1]) for c,r in zip(cases,res) if not r[0]]
print(len(cases),'cases, clean',len(ok))
cnt=collections.Counter((c[1],c[2],re.search(r'E\d{4}',m).group(0) if re.search(r'E\d{4}',m) else '?') for c,m in bad)
if len(sys.argv) > 3:
    for k,n in sorted(cnt.items()): print(n,*k)
rnd=0
os.makedirs(D+'all',exist_ok=True)
failed=[]
while ok:
    rnd+=1; src=pre+''.join(c[4] for c in ok)+''.join(c[5] for c in ok); open(D+'all/main.flow','w',encoding='utf8').write(src)
    r=subprocess.run([exe,'build','main.flow','--out','m.exe'],cwd=D+'all',capture_output=True)
    if r.returncode==0: break
    logs=glob.glob(D+'all/target/flow-build/*/cargo.log'); log=open(logs[0],encoding='utf8',errors='replace').read(); rs=glob.glob(D+'all/target/flow-build/*/src/main.rs')[0]
    lines=open(rs,encoding='utf8').read().split('\n'); badids={}
    for m in re.finditer(r'^error(\[E\d+\])?: (.*?)\n\s*--> src[\\/]main\.rs:(\d+)',log,re.M):
        n=int(m.group(3))-1
        while n>=0:
            q=re.match(r'\s*(?:async )?fn (?:c|rd|ow)(\d+)\b',lines[n])
            if q: badids.setdefault(int(q.group(1)),(m.group(1) or '')+m.group(2)); break
            n-=1
    if not badids: print('KHONG ROUTE',(r.stderr or r.stdout).decode('utf8','replace')[:300],log[-1500:]); break
    failed+=[(c,badids[c[0]]) for c in ok if c[0] in badids]; ok=[c for c in ok if c[0] not in badids]
print('rounds',rnd,'build fail',len(failed))
for c,e in failed: print(c[1],'|',c[2],'|',c[3],'|',e[:90])
if r.returncode==0:
    x=subprocess.run([D+'all/m.exe'],capture_output=True); print('run rc',x.returncode,x.stderr.decode('utf8','replace')[-300:])
    if x.returncode: sys.exit(1)
sys.exit(1 if failed or r.returncode else 0)
