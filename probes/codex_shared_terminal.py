# Codex terminal UI and a second client share one app-server through a private socket file.
import subprocess,json,sys,time,os,pty,select,re,fcntl,termios,struct,socket,base64,signal
cwd,sock=sys.argv[1:3];T0=time.time()
if os.path.exists(sock):os.unlink(sock)
trust=['-c',f'projects."{cwd}".trust_level="trusted"']
srv=subprocess.Popen(['codex','app-server','--listen','unix://'+sock,*trust],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,cwd=cwd)
while not os.path.exists(sock) and time.time()-T0<10:time.sleep(.1)
class WS:
    def __init__(s):
        s.s=socket.socket(socket.AF_UNIX);s.s.connect(sock);s.b=b'';s.n=0;s.ev=[]
        s.s.sendall(b'GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: '+base64.b64encode(os.urandom(16))+b'\r\n\r\n')
        s.s.settimeout(5)
        while b'\r\n\r\n' not in s.b:s.b+=s.s.recv(4096)
        h,s.b=s.b.split(b'\r\n\r\n',1);print('socket handshake:',h.split(b'\r\n')[0].decode());s.s.settimeout(.2)
    def frame(s,op,d):
        k=os.urandom(4);n=len(d);h=bytes([128|op])+(bytes([128|n]) if n<126 else bytes([254])+struct.pack('>H',n) if n<65536 else bytes([255])+struct.pack('>Q',n));s.s.sendall(h+k+bytes(c^k[i%4] for i,c in enumerate(d)))
    def send(s,m):s.frame(1,json.dumps(m).encode())
    def poll(s):
        try:s.b+=s.s.recv(1<<20)
        except (TimeoutError,socket.timeout):pass
        out=[]
        while len(s.b)>=2:
            n=s.b[1]&127;o=2
            if n==126:
                if len(s.b)<4:break
                n=struct.unpack('>H',s.b[2:4])[0];o=4
            elif n==127:
                if len(s.b)<10:break
                n=struct.unpack('>Q',s.b[2:10])[0];o=10
            if len(s.b)<o+n:break
            op=s.b[0]&15;d=s.b[o:o+n];s.b=s.b[o+n:]
            if op==9:s.frame(10,d)
            elif op==1:out.append(json.loads(d))
        return out
    def call(s,m,p):
        s.n+=1;i=s.n;s.send({'id':i,'method':m,'params':p});e=time.time()+8
        while time.time()<e:
            for r in s.poll():
                if r.get('id')==i and 'method' not in r:
                    if 'error' in r:print('ERROR',m,r['error'])
                    return r.get('result')
                s.ev.append(r)
w=WS();w.call('initialize',{'clientInfo':{'name':'office_probe','title':'Office probe','version':'0.0.1'}});w.send({'method':'initialized'})
env={k:v for k,v in os.environ.items() if not k.startswith(('CLAUDE','CODEX'))};env['TERM']='xterm-256color'
pid,fd=pty.fork()
if pid==0:os.chdir(cwd);os.execvpe('codex',['codex','--remote','unix://'+sock,'-a','on-request','-s','read-only',*trust],env)
fcntl.ioctl(fd,termios.TIOCSWINSZ,struct.pack('HHHH',36,100,0,0))
def screen(sec):
    b=b'';e=time.time()+sec
    while time.time()<e:
        if select.select([fd],[],[],.1)[0]:
            try:d=os.read(fd,65536)
            except OSError:break
            b+=d
            if b'\x1b[6n' in d:os.write(fd,b'\x1b[1;1R')
            if b'\x1b[c' in d:os.write(fd,b'\x1b[?62;c')
    t=re.sub(rb'\x1b\[\d*C',b' ',b);t=re.sub(rb'\x1b\[[0-9;]*H',b'\n',t);t=re.sub(rb'\x1b\[[0-9;?<>=]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[=>()78M][0-9A-Z]?',b'',t);return '\n'.join(l.strip() for l in t.decode('utf8','replace').replace('\r','\n').split('\n') if l.strip())
t=screen(7);print('TERMINAL START:\n'+t[-450:])
tid=None
try:
    os.write(fd,b'\x1b[200~Run exactly this shell command and nothing else, asking for approval if needed: touch two.txt\x1b[201~');screen(.7);os.write(fd,b'\r')
    asked=None;e=time.time()+28;seen=[]
    while time.time()<e:
        screen(.3)
        if not tid:
            l=(w.call('thread/loaded/list',{}) or {}).get('data',[])
            if l:tid=l[0];w.call('thread/resume',{'threadId':tid});print('app found and joined the chat')
        for r in w.ev+w.poll():
            m=r.get('method','');seen.append(m)
            if m.endswith('requestApproval') and not asked:
                asked=1;print('app also received approval:',r['params'].get('command'));t=screen(1);print('terminal shows dialog:',bool(re.search('Yes|approve|proceed',t)) );w.send({'id':r['id'],'result':{'decision':'accept'}})
        w.ev=[]
        if 'turn/completed' in seen:break
    print('MB terminal/server:',[int(subprocess.run(['ps','-o','rss=','-p',str(p)],capture_output=True,text=True).stdout or 0)//1024 for p in(pid,srv.pid)])
    t=screen(1.5);print('file exists:',os.path.exists(cwd+'/two.txt'),'| events:',sorted(set(seen)));print('TERMINAL END:\n'+t[-300:])
finally:
    if tid:w.call('thread/delete',{'threadId':tid})
    for p in(pid,srv.pid):
        try:os.kill(p,signal.SIGTERM)
        except ProcessLookupError:pass
    print('seconds:',round(time.time()-T0))
