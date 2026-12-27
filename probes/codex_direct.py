import subprocess,json,sys,time,os,threading,queue
cwd=sys.argv[1];T0=time.time();lim=55
class C:
    def __init__(s):
        s.p=subprocess.Popen(['codex','app-server'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True);s.q=queue.Queue();s.n=0
        threading.Thread(target=lambda:[s.q.put(json.loads(l)) for l in s.p.stdout if l.strip()],daemon=True).start()
        s.call('initialize',{'clientInfo':{'name':'office_probe','title':'Office probe','version':'0.0.1'}});s.send({'method':'initialized'})
    def send(s,m):s.p.stdin.write(json.dumps(m)+'\n');s.p.stdin.flush()
    def next(s):return s.q.get(timeout=max(.1,lim-(time.time()-T0)))
    def call(s,m,p):
        s.n+=1;s.send({'id':s.n,'method':m,'params':p})
        while True:
            r=s.next()
            if r.get('id')==s.n and 'method' not in r:
                if 'error' in r:print('ERROR',m,r['error'])
                return r.get('result')
    def turn(s,tid,x):
        s.call('turn/start',{'threadId':tid,'input':[{'type':'text','text':x}],'effort':'low'});out=''
        while True:
            r=s.next();m=r.get('method','')
            if m.endswith('requestApproval'):print(' approval asked:',m,'|',r['params'].get('command'));s.send({'id':r['id'],'result':{'decision':'accept'}})
            elif m=='thread/status/changed':print(' status:',json.dumps(r['params']['status']))
            elif m=='item/completed' and r['params']['item']['type']=='agentMessage':out=r['params']['item']['text']
            elif m=='turn/completed':return out
c=C();t=c.call('thread/start',{'cwd':cwd,'approvalPolicy':'untrusted','sandbox':'workspace-write'});tid=t['thread']['id']
print('1) reply:',c.turn(tid,'Run exactly this shell command and nothing else: touch one.txt'));print('1) file exists:',os.path.exists(cwd+'/one.txt'))
rss=subprocess.run(['ps','-o','rss=','-p',str(c.p.pid)],capture_output=True,text=True).stdout;print('app-server MB',int(rss)//1024)
c.p.terminate();c.p.wait();c=C();c.call('thread/resume',{'threadId':tid});print('2) after restart and resume:',c.turn(tid,'Which file did you create? Name only.'))
c.call('thread/delete',{'threadId':tid});print('test chat deleted; seconds:',round(time.time()-T0));c.p.terminate()
