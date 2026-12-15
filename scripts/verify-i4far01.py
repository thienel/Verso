import sys,json,tempfile,hashlib
from pathlib import Path
sys.path.insert(0,str(Path.cwd()/'scripts'));import sim
from PIL import Image,ImageDraw
out=Path(tempfile.mkdtemp(prefix='verso-i4far01-',dir='/private/tmp'));art=sim.ROOT.parent/'Verso Reader Redesign/artifacts/i4far01';art.mkdir(parents=True,exist_ok=True)
lib=sim.books(out/'Books','selection.epub');data=sim.state(out/'data',lib,{'translate_provider':'deepl','deepl_api_key':'synthetic:fx','koreader_progress':False,'check_updates':False})
cases=[]
def run(name,steps):
 png=out/(name+'.png');end=out/(name+'.end');sim.run(png,[*steps,'--settle','--checkpoint',str(end)],data,lib,device='pw5',screen='settings/translate',env={'VERSO_KOREADER':str(out/'no-koreader'),'VERSO_STORAGE':str(out/'storage'),'VERSO_CACHE':str(out/'cache'),'XDG_DATA_HOME':str(out/'xdg')},checkpoints={end:lambda p:p.kill()},codes=(-9,),log=out/(name+'.log'));s=json.loads(png.with_suffix('.state.json').read_text());cases.append({'name':name,'state':s});return s,png
def tap(r):
 if isinstance(r,dict):r=[r[k] for k in ['x','y','w','h']]
 x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
s,_=run('base',[]);(data/'settings.json.tmp').mkdir();steps=tap(s['overlay']['key_action'])+['--text','synthetic-new:fx','--edit','submit'];f,a=run('active',steps);assert f['overlay']['save_failure']['active'];k,b=run('kept',steps+tap(f['overlay']['save_failure']['buttons'][0]));assert not k['overlay']['save_failure']['active'];assert any(r['id']=='save_failure' for r in k['rows'])
ims=[Image.open(p).convert('RGB').resize((360,480)) for p in [a,b]];sheet=Image.new('RGB',(752,520),'#ddd');d=ImageDraw.Draw(sheet)
for i,im in enumerate(ims):d.text((16+i*368,8),['Active Recovery: same-owner status hidden','Keep here: persistent status restored'][i],fill='black');sheet.paste(im,(16+i*368,32))
sheet.save(art/'settings.png')
ims=[Image.open('/private/tmp/i4far01-render/connectivity-'+str(i)+'.png').convert('RGB').resize((360,480)) for i in range(2)];sheet=Image.new('RGB',(752,520),'#ddd');d=ImageDraw.Draw(sheet)
for i,im in enumerate(ims):d.text((16+i*368,8),'Independent failure '+str(i+1),fill='black');sheet.paste(im,(16+i*368,32))
sheet.save(art/'connectivity.png');(art/'verification.json').write_text(json.dumps({'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'fixture_root':str(out),'cases':cases,'scope':'Production desktop Settings; actual App/DrawerWorker native fixture connectivity. Checkpoint captures terminate with SIGKILL. Synthetic inputs only.'},indent=2))
print(out)
