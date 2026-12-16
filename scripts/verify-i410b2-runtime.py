#!/usr/bin/env python3
"""Verify the shipping desktop Transfer/browser workflow using shared sim helpers."""
import sys,tempfile,json,socket,subprocess,os,hashlib
from pathlib import Path
sys.path.insert(0,str(Path.cwd()/'scripts'));import sim
out=Path(tempfile.mkdtemp(prefix='verso-b2-shipping-',dir='/private/tmp'));storage=out/'storage';app=storage/'verso-redesign';books=app/'books';books.mkdir(parents=True);(books/'A.md').write_text('# Shipping seed\n\nDisposable book.\n');(app/'data/exports').mkdir(parents=True)
st=sim.state(app/'data',books,{'setup_done':True,'check_updates':False,'koreader_progress':False});(app/'data/exports').mkdir(parents=True,exist_ok=True)
with socket.socket() as sock:sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
marker=out/'browser-ready';art=Path(os.environ.get('VERSO_TRANSFER_EVIDENCE',str(sim.ROOT.parent/'Verso Reader Redesign/artifacts/i410b2')));art.mkdir(parents=True,exist_ok=True);binary=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
def check(process):
 env={**os.environ,'VERSO_B2_RUNTIME_URL':f'http://127.0.0.1:{port}','VERSO_B2_RUNTIME_BOOKS':str(books)}
 subprocess.run(['node','scripts/verify-i410b2.cjs','--shipping'],cwd=sim.ROOT,env=env,check=True)
sim.run(art/'native-done.png',['--settle','--checkpoint',str(marker),'--tap','942,72','--settle'],st,books,size=((1080,1440),300),screen='transfer',env={'VERSO_SIM_FILES':str(storage),'VERSO_SIM_TRANSFER':'code=4827','VERSO_TRANSFER_PORT':str(port)},checkpoints={marker:check},log=out/'native.log')
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==binary
with socket.socket() as sock:assert sock.connect_ex(('127.0.0.1',port))!=0
(art/'shipping.json').write_text(json.dumps({'binary_sha256':binary,'storage':str(storage),'result':'Real shipping desktop executable, browser uploads/download, native Done then closed listener; simulated platform only.','state':json.loads((art/'native-done.state.json').read_text())},indent=2))
print('Shipping browser and native Done passed',binary)
