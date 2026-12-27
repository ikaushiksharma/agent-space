# Hosts a real Claude session, receives its hooks, and tests approve-by-hook, approve-by-key and resume.
import pty,os,select,time,re,sys,fcntl,termios,struct,signal,json,threading,uuid,http.server
cwd=sys.argv[1];sid=str(uuid.uuid4());TOKEN=uuid.uuid4().hex;events=[];hold={'mode':'hold'};release=threading.Event();T0=time.time()
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self,*a):pass
    def do_POST(self):
        d=json.loads(self.rfile.read(int(self.headers['Content-Length'])));ok=self.headers.get('Authorization')=='Bearer '+TOKEN
        events.append((round(time.time()-T0,1),d['hook_event_name'],d.get('tool_name'),d.get('session_id')==sid,ok));out=b''
        if d['hook_event_name']=='PermissionRequest' and hold['mode']=='hold':
            release.wait(40);out=json.dumps({'hookSpecificOutput':{'hookEventName':'PermissionRequest','decision':{'behavior':'allow'}}}).encode()
        try:self.send_response(200);self.send_header('Content-Length',str(len(out)));self.end_headers();self.wfile.write(out)
        except Exception as e:events.append(('reply failed',type(e).__name__))
srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H);threading.Thread(target=srv.serve_forever,daemon=True).start()
hk=[{'hooks':[{'type':'http','url':f'http://127.0.0.1:{srv.server_port}/h','timeout':60,'headers':{'Authorization':'Bearer '+TOKEN}}]}]
settings=json.dumps({'hooks':{e:hk for e in ['UserPromptSubmit','PreToolUse','PermissionRequest','PostToolUse','Stop','SessionEnd']}})
env={k:v for k,v in os.environ.items() if not k.startswith('CLAUDE')};env['TERM']='xterm-256color'
def start(*a):
    pid,fd=pty.fork()
    if pid==0:
        os.chdir(cwd);os.execvpe('claude',['claude','--model','haiku','--permission-mode','manual','--settings',settings,*a],env)
    fcntl.ioctl(fd,termios.TIOCSWINSZ,struct.pack('HHHH',36,100,0,0));return pid,fd
def read(fd,sec,until=None):
    b=b'';e=time.time()+sec
    while time.time()<e:
        if select.select([fd],[],[],.2)[0]:
            try:b+=os.read(fd,65536)
            except OSError:break
        if until and until():break
    t=re.sub(rb'\x1b\[\d*C',b' ',b);t=re.sub(rb'\x1b\[[0-9;?<>=]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[=>()][0-9A-Z]?',b'',t)
    return '\n'.join(l.rstrip() for l in t.decode('utf8','replace').replace('\r','\n').split('\n') if l.strip())
has=lambda n,c=1:lambda:sum(e[1]==n for e in events if len(e)==5)>=c
def say(fd,x):os.write(fd,b'\x1b[200~'+x.encode()+b'\x1b[201~');time.sleep(.6);os.write(fd,b'\r')
def stop(pid):
    os.kill(pid,signal.SIGTERM);time.sleep(2)
    try:os.waitpid(pid,os.WNOHANG)
    except ChildProcessError:pass
pid,fd=start('--session-id',sid);t=read(fd,8)
if 'trust' in t.lower():os.write(fd,b'\x1b[B');time.sleep(.5);os.write(fd,b'\r');t=read(fd,6)
say(fd,'Use Bash to run exactly: touch one.txt');read(fd,60,has('PermissionRequest'));t=read(fd,5)
print('A) hook held open, screen shows dialog:',bool(re.search(r'proceed|Yes',t)));print(t[-500:])
release.set();read(fd,40,has('Stop'));print('A) approved by hook, file exists:',os.path.exists(cwd+'/one.txt'))
hold['mode']='empty';say(fd,'Use Bash to run exactly: touch two.txt');read(fd,60,has('PermissionRequest',2));t=read(fd,3);print('B) empty hook reply, dialog text:');print(t[-500:])
os.write(fd,b'\r');read(fd,40,has('Stop',2));print('B) approved by Enter key, file exists:',os.path.exists(cwd+'/two.txt'));stop(pid)
n=len(events);pid,fd=start('--resume',sid);t=read(fd,8);print('C) resumed, old chat visible:','one.txt' in t)
say(fd,'Which two files did you create? Answer with names only.');t=read(fd,60,has('Stop',3));t+=read(fd,2);print(t[-400:]);stop(pid)
for e in events:print(e)
