#!/usr/bin/env python3
"""I4.9.A final-binary scenarios; disposable state, simulated device radios only."""
from pathlib import Path
import hashlib, json, shutil, subprocess, socket
import sim
OUT=sim.out_dir('verso-i49a',clean=True,root=sim.work_dir())
LIB=sim.books(OUT/'Library','selection.epub')
BASE=sim.state(OUT/'base',LIB,{'drawer_tiles':['connections','wifi','bluetooth','ssh'],'drawer_enabled':True,'koreader_progress':False,'progress_sync':{'on':False}})
REPORT={'batch':'I4.9.A','source':subprocess.check_output(['git','-C',str(sim.ROOT),'rev-parse','HEAD'],text=True).strip(),
 'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'provenance':'Final desktop production binary; simulated platform radios/SSH, disposable book/settings; not Kindle, Linux-process or provider acceptance.','cases':[]}
KEEP={'settings','settings-wide','grouped','grouped-wide'}
def clone(name,changes=None):
 p=OUT/('state-'+name);shutil.copytree(BASE,p)
 if changes:
  raw=json.loads((p/'settings.json').read_text());raw.update(changes);(p/'settings.json').write_text(json.dumps(raw))
 return p
def transfer_environment():
 with socket.socket() as listener:
  listener.bind(('127.0.0.1',0));port=listener.getsockname()[1]
 return {'VERSO_TRANSFER_PORT':str(port)}
def raw(p):return json.loads((p/'settings.json').read_text())
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 x,y,w,h=r;return ['--tap',f'{x+w//2},{y+h//2}']
def row(r,id):return next(x for x in r['rows']if x['id']==id)
def opening(wide=False):return ['--swipe','720,10,720,700'if wide else'540,10,540,800']
def tile(r,id):return next(x['rect']for x in r['drawer']['tiles']if x['id']==id)
def run(name,steps=(),state=None,screen='settings/wifi',env=None,checkpoints=None):
 state=state or clone(name)
 assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==REPORT['binary_sha256'],'Binary changed during scenario collection'
 png=OUT/(name+'.png');sim.run(png,[*steps,'--settle'],state,LIB,size=((1080,1440),300),screen=screen,env=env,checkpoints=checkpoints,log=OUT/(name+'.log'))
 r=json.loads(png.with_suffix('.state.json').read_text());REPORT['cases'].append({'name':name,'state':r})
 if name not in KEEP:png.unlink(missing_ok=True)
 (OUT/'verification.json').write_text(json.dumps(REPORT,indent=2));return r
for wide in [False,True]:
 suffix='-wide'if wide else'';st=clone('settings'+suffix,{'orientation':'landscape'if wide else'portrait'})
 r=run('settings'+suffix,state=st);ov=r['overlay']
 assert ov['wifi_radio']is True and ov['wifi_auto']is True and ov['demands']==0 and ov['active_requests']==0
 assert [x['id']for x in r['rows']]==['wifi','bluetooth','ssh','transfer','wifi_auto']
 assert r['page']==1 and r['pages']==1
 assert all([row(r,id)['rect']['w'],row(r,id)['rect']['h']]==[132,132]for id in ['wifi','bluetooth','ssh'])
 assert all(row(r,id)['note']is None for id in ['wifi','bluetooth','ssh'])
 assert row(r,'transfer')['label']=='File transfer' and row(r,'transfer')['rect']==row(r,'transfer')['row']
 assert row(r,'transfer')['rect']['h']==132
 transfer_env=transfer_environment()
 destination=run('settings-file-transfer'+suffix,tap(row(r,'transfer')['rect']),clone('transfer-nav'+suffix,{'orientation':'landscape' if wide else 'portrait'}),env=transfer_env)
 assert destination['screen']=='TransferScreen'
 returned=run('settings-transfer-return'+suffix,tap(row(r,'transfer')['rect'])+['--settle','--tap','88,77'],clone('settings-transfer-return'+suffix,{'orientation':'landscape' if wide else 'portrait'}),env=transfer_environment())
 assert returned['screen']=='settings-page' and returned['id']=='wifi'
 assert returned['overlay']['active_requests']==0 and returned['overlay']['demands']==0
 policy_open=[]
 policy_page=r
 toggle=tap(row(r,'wifi')['rect']);off=toggle;on=toggle+toggle;policy_bytes=(st/'settings.json').read_bytes();r=run('direct-on'+suffix,on,st);assert r['overlay']['wifi_radio']is True
 assert raw(st).get('wifi_auto',True)is True and r['overlay']['demands']==0
 r=run('direct-off'+suffix,off,st);assert r['overlay']['wifi_radio']is False
 assert raw(st).get('wifi_auto',True)is True and r['overlay']['wifi_pending']is None
 assert (st/'settings.json').read_bytes()==policy_bytes,'Direct radio actions must not rewrite raw policy/preferences'
 # Both Settings and grouped Connections share saved policy; direct radio remains independent.
 st2=clone('policy'+suffix,{'orientation':'landscape'if wide else'portrait'})
 policy=policy_open+tap(row(policy_page,'wifi_auto')['rect']);r=run('automatic-off'+suffix,policy,st2)
 assert raw(st2)['wifi_auto']is False and r['overlay']['wifi_radio']is True and r['overlay']['demands']==0
 r=run('manual-radio-policy-off'+suffix,on,st2)
 assert raw(st2)['wifi_auto']is False and r['overlay']['wifi_radio']is True
 # New explicit SSH start under Automatic activates/joins before server start; Manual Off stops it.
 st3=clone('ssh'+suffix,{'orientation':'landscape'if wide else'portrait'})
 ssh=off+tap(row(r,'ssh')['rect']);active=run('ssh-demand'+suffix,ssh,st3)
 assert active['overlay']['wifi_radio']is True and active['overlay']['wifi_joined']is True
 assert next(x for x in active['overlay']['services']if x['service']=='SSH')['confirmed']is True
 stopped=run('ssh-dependency-off'+suffix,ssh+tap(row(active,'wifi')['rect']),st3)
 assert stopped['overlay']['wifi_radio']is False and next(x for x in stopped['overlay']['services']if x['service']=='SSH')['confirmed']is False
 assert raw(st3).get('wifi_auto',True)is True
 # Independent Bluetooth intent survives direct Wi-Fi control in the simulated adapter.
 bt=tap(row(r,'bluetooth')['rect']);r=run('bluetooth-independent'+suffix,bt+off,clone('bt'+suffix,{'orientation':'landscape'if wide else'portrait'}))
 assert next(x for x in r['overlay']['services']if x['service']=='Bluetooth')['confirmed']is True
 assert r['overlay']['wifi_radio']is False
 # Group and individual widget share the same worker; outside dismissal is consumed one level.
 st=clone('grouped'+suffix,{'orientation':'landscape'if wide else'portrait'})
 parent=run('parent'+suffix,opening(wide),st,None)
 child=opening(wide)+tap(tile(parent,'connections'));group=run('grouped'+suffix,child,st,None)
 assert group['drawer']['child']=='connections'
 services=group['drawer']['connections'];assert all(x['target'][2:]==[132,132]for x in services)
 assert all(x['confirmed']is (x['service']=='Wi-Fi') and x['pending']is None for x in services)
 assert all(x['detail']==''for x in services)
 assert group['drawer']['automatic_wifi']['saved'] is True and group['drawer']['automatic_wifi']['enabled']
 assert group['drawer']['file_transfer']['enabled']
 destination=run('group-file-transfer'+suffix,child+tap(group['drawer']['file_transfer']['row']),clone('group-transfer-nav'+suffix,{'orientation':'landscape' if wide else 'portrait'}),screen=None,env=transfer_environment())
 assert destination['screen']=='TransferScreen'
 returned=run('group-transfer-return'+suffix,child+tap(group['drawer']['file_transfer']['row'])+['--settle','--tap','88,77'],clone('group-transfer-return'+suffix,{'orientation':'landscape' if wide else 'portrait'}),screen=None,env=transfer_environment())
 assert returned['drawer']['child']=='connections' and returned['drawer']['automatic_wifi']['saved'] is True
 assert group['drawer']['connections_content_bottom'] <= group['drawer']['connections_handle'][1]
 policy_target=group['drawer']['automatic_wifi']['target']
 policy_changed=run('group-automatic-off'+suffix,child+tap(policy_target),st,None)
 assert policy_changed['drawer']['child']=='connections' and policy_changed['drawer']['wifi_radio'] is True
 assert policy_changed['drawer']['automatic_wifi']['saved'] is False and raw(st)['wifi_auto'] is False
 policy_restored=run('group-automatic-restored'+suffix,child+tap(policy_target),st,None)
 # A fresh replay starts from the saved Off preference; one explicit tap restores On.
 assert policy_restored['drawer']['child']=='connections' and policy_restored['drawer']['wifi_radio'] is True
 assert policy_restored['drawer']['automatic_wifi']['saved'] is True and raw(st)['wifi_auto'] is True
 if wide:assert group['drawer']['rect']==[576,0,864,1080]
 wifi=next(x for x in services if x['service']=='Wi-Fi');r=run('group-direct-on'+suffix,child+tap(wifi['target'])+tap(wifi['target']),st,None)
 assert r['drawer']['wifi_radio']is True and r['drawer']['wifi_auto']is True
 assert next(x for x in r['drawer']['connections']if x['service']=='Wi-Fi')['confirmed']is True
 outside=['--tap','20,950'if wide else'20,1300']
 restored=run('outside-parent'+suffix,child+outside,st,None);assert restored['drawer']['child']=='none'
 closed=run('outside-caller'+suffix,child+outside+outside,st,None);assert closed['drawer']is None
 widget=run('widget-direct-on'+suffix,opening(wide)+tap(tile(parent,'wifi'))+tap(tile(parent,'wifi')),st,None)
 assert widget['drawer']['wifi_radio']is True and next(x for x in widget['drawer']['tiles']if x['id']=='wifi')['state']=='On'
 print('PASS',suffix or'portrait')
# Existing font/theme and preference compatibility boundaries use the same source owner.
r=run('literata-dark',state=clone('font',{'ui_font':{'name':'Literata','file':str(sim.ROOT/'assets/fonts/Literata-Regular.ttf')},'dark_mode':True}));assert r['overlay']['demands']==0
for prefs in [
 {'drawer_tiles':['wifi','bluetooth','ssh'],'drawer_enabled':False},
 {'drawer_tiles':['system_info','wifi','bluetooth','ssh','transfer','sleep','exit','report','refresh','orientation'],'drawer_enabled':True},
]:
 st=clone('legacy-'+str(len(REPORT['cases'])),prefs);before=(st/'settings.json').read_bytes();run('raw-preferences-'+str(len(REPORT['cases'])),state=st)
 assert (st/'settings.json').read_bytes()==before,'Connections inspection must not rewrite raw preferences'
# Reader presented position and one-level dismissal stay with the Reader owner.
st=clone('reader');prefix=['--book',str(LIB/'selection.epub'),'--settle']
baseline=run('reader-baseline',prefix,st,None);assert baseline['screen']=='Reader'and baseline['presented']and baseline['ready']
parent=run('reader-drawer',prefix+opening(),st,None)
child=prefix+opening()+tap(tile(parent,'connections'));panel=run('reader-connections',child,st,None)
wifi=next(x for x in panel['drawer']['connections']if x['service']=='Wi-Fi')
changed=run('reader-radio-change',child+tap(wifi['target']),st,None)
assert changed['presented']['position']==baseline['presented']['position']
restored=run('reader-restored',child+tap(wifi['target'])+['--tap','20,1300','--tap','20,1300'],st,None)
assert restored['drawer']is None and restored['presented']['position']==baseline['presented']['position']
transfer_return=run('reader-transfer-return',child+tap(panel['drawer']['file_transfer']['row'])+['--settle','--tap','88,77'],clone('reader-transfer-return'),screen=None,env=transfer_environment())
assert transfer_return['screen']=='Reader' and transfer_return['drawer']['child']=='connections'
assert transfer_return['presented']['position']==baseline['presented']['position']
print(f"PASS: {len(REPORT['cases'])} final-binary scenarios; {REPORT['binary_sha256']}")
