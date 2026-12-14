#!/usr/bin/env python3
"""Compare actual original/current shell report paths on synthetic fault logs."""
import hashlib,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
OUT=Path(os.environ.get('VERSO_REPORT_PARITY_OUT', ROOT.parent/'Verso Reader Redesign/artifacts/i49br01'))
OUT.mkdir(parents=True,exist_ok=True)
old=subprocess.check_output(['git','show','141e247a:dist/kindle/verso/tools/report.sh'],cwd=ROOT,text=True)
# BSD awk cannot accept multiline -v values on this host. Pass exactly the
# same root/secret strings via ENVIRON, preserving original projection grammar.
old=old.replace('awk -v roots_raw="${roots_data}" -v secrets_raw="${secrets_data}" -v storage_root="${ROOT}"', 'R01_ROOTS="${roots_data}" R01_SECRETS="${secrets_data}" awk -v storage_root="${ROOT}"')
old=old.replace('BEGIN {\n        n_roots = 0', 'BEGIN {\n        roots_raw=ENVIRON["R01_ROOTS"]; secrets_raw=ENVIRON["R01_SECRETS"]\n        n_roots = 0')
new=(ROOT/'dist/kindle/verso/tools/report.sh').read_text()
faults=[('credential-save','verso::screens::settings::translate','saving translation settings: No space left (os error 28)','credential-save','disk-full'),('storage-read','verso::store','reading record: Permission denied (os error 13)','read','permission-denied'),('storage-write','verso::store::position','saving position: Read-only file system (os error 30)','position-save','read-only'),('network','verso::online::worker','online: translation: HTTP 401 after 25ms','translation-request','authentication'),('worker','verso::dictionary::worker','worker timed out waiting for result','worker-timeout','timeout'),('rollback','verso::update','rollback failed: Input/output error (os error 5)','rollback','rollback-failed')]
faults += [('quota','verso::online::worker','online: translation: QuotaExceeded after 12ms','translation-request','quota'),('disconnected','verso::online::worker','online: translation: NoConnection after 12ms','translation-request','unreachable'),('obsolete','verso::online::worker','online: translation: Obsolete after 12ms','translation-request','cancelled'),('response','verso::online::worker','online: translation: bad response after 12ms','translation-request','invalid-response'),('frame','verso::main','frame check 2.0 s after the launch frame: framebuffer intact','frame-check','frame-intact')]
faults += [('frame-overwritten','verso::main','frame check 2.0 s after the wake frame: framebuffer OVERWRITTEN in 3 of 40 rows, panel rows 100 to 200','frame-check','frame-overwritten'),('touch-wake','verso::main','first touch 1.2 s after the wake frame','display-timing','unspecified'),('mdns','verso::platform::mdns',"mDNS: couldn't start the responder: No space left (os error 28)",'service-start-failed','disk-full'),('listener','verso::transfer','Wi-Fi transfer: port 8080 is in use','listener-bind-failed','address-in-use'),('worker-start','verso::platform::wifi','starting the Wi-Fi thread: Permission denied (os error 13)','worker-failure','permission-denied')]
faults += [('recovery','launcher:', 'launcher: finishing an interrupted rollback','update-recovery','interrupted-rollback'),('startup-timeout','launcher:', "launcher: the new version hasn't started after 12 s; stopping it",'update-start-timeout','timeout')]
original_crash={}
receipt={'original':'141e247a','report_source_sha256':hashlib.sha256(new.encode()).hexdigest(),'current_working_source':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),'original_host_adapter':'multiline awk -v strings passed unchanged through ENVIRON on BSD host; no diagnostic algorithm changes','reports':[],'comparison':[]}
with tempfile.TemporaryDirectory(prefix='report-parity-',dir='/private/tmp') as tmp:
 base=Path(tmp)
 for label,script,prefix in [('original',old,'verso'),('redesign',new,'verso-redesign')]:
  root=base/label;app=root/prefix;data=app/'data';data.mkdir(parents=True)
  update=app/'update';update.mkdir();(update/'rollback.json').write_text('{"format":1,"from":"0.4.0","to":"0.3.0","reason":"exit","status":139,"time":1797242400,"log":["former-canary"]}')
  (data/'settings.json').write_text('{"deepl_api_key":"synthetic-current-canary","future":{"secret":"unknown-canary"}}')
  header='=== Verso session ===\nversion: 0.4.0 (b4f9cd93, static musl)\norientation: Portrait\nscreen: pw5 1236x1648 @ 300 dpi\n=== end session ===\n'
  messages=''.join(f'[2026-12-14T10:00:{i:02d}.123Z ERROR {target}] {message}\n' for i,(_,target,message,_,_) in enumerate(faults))
  log=header+messages+'fatal signal: SIGSEGV (11) code=1 (SEGV_MAPERR)\n  #0 verso+0x1234\nformer-canary 秘密 unknown-canary Personal-Book-Title https://user:token@private.invalid SSH-PRIVATE-MATERIAL\n'
  (app/(prefix+'.log')).write_text(log)
  path=root/'report.sh';path.write_text(script);collector=root/'collector.sh';collector.write_text("echo 'Hardware fixture memory=1024 KiB'\n")
  results={}
  for mode in ['crash','report']:
   env={**os.environ,'VERSO_STORAGE_ROOT':str(root),'VERSO_DATA':str(data),'VERSO_COLLECTOR':str(collector)}
   result=subprocess.run(['sh',str(path),mode],env=env,capture_output=True,text=True,timeout=15)
   assert result.returncode==0, (label,mode,result.stderr)
   report=Path(result.stdout.strip()).read_text();results[mode]=report
   artifact=(('original-'if label=='original'else'')+mode+'-synthetic.txt')
   normalized=report.replace(str(root),'<synthetic-root>')
   (OUT/artifact).write_text(normalized)
   if mode=='report':
    for value in ['"from":"0.4.0"','"to":"0.3.0"','"reason":"exit"','"status":139','"time":1797242400']:assert value in report,(label,value)
   if label=='redesign':
    for secret in ['former-canary','秘密','unknown-canary','Personal-Book-Title','private.invalid','SSH-PRIVATE-MATERIAL']:assert secret not in report
    for _,_,_,event,cause in faults:assert 'event='+event in report and 'cause='+cause in report
    assert '0:verso+0x1234' in report and '2026-12-14T10:00:00' in report
   receipt['reports'].append({'implementation':label,'mode':mode,'sha256':hashlib.sha256(report.encode()).hexdigest(),'production_path':'report.sh '+mode,'artifact':artifact,'artifact_sha256':hashlib.sha256(normalized.encode()).hexdigest()})
  if label=='original':
   original_crash={'signal_code_available':'SEGV_MAPERR' in results['crash'],'module_offset_available':'verso+0x1234' in results['crash']}
  for name,_,message,event,cause in faults:
   if label=='original':
    assert message in results['crash'] and message in results['report'],name
    receipt['comparison'].append({'fault':name,'original':{'raw_message_available':message in results['crash'] and message in results['report'],'message':message,'envelope':'timestamp, severity and module retained by original raw log export'},'protected':'credential values, paths, arbitrary payloads and reading identifiers','remaining_gap':'unrecognized free-form legacy explanations require a privacy-reviewed local export decision; not automatic parity'})
   else:
    row=next(x for x in receipt['comparison'] if x['fault']==name);index=next(i for i,x in enumerate(faults)if x[0]==name)
    for mode,body in results.items():
     assert any(f'time=2026-12-14T10:00:{index:02d}.123Z' in line and 'event='+event+' ' in line and 'cause='+cause+' 'in line for line in body.splitlines()),(mode,name)
    row['redesign']={'event':event,'cause':cause,'timestamp_and_order':True,'diagnosable_fixture':True,'evidence':[line for line in results['crash'].splitlines() if f'time=2026-12-14T10:00:{index:02d}.123Z' in line and 'event='+event+' 'in line]}
  if label=='redesign':
   for mode,body in results.items():
    assert 'overwritten=3_of_40_rows,_panel_rows_100_to_200' in body,(mode,'frame extents')
    assert 'metrics=first_touch_1.2_s_after_the_wake_frame' in body,(mode,'wake association')
 receipt['comparison'].append({'fault':'crash','original':original_crash,'redesign':{'evidence':[line for line in results['crash'].splitlines() if 'event=fatal-signal 'in line or 'event=module-offset 'in line],'diagnosable_fixture':True},'protected':'arbitrary panic payloads, memory/register dumps and unknown modules remain local','remaining_gap':'unknown module symbols and free-form panic explanations require owner workflow decision'})
with tempfile.TemporaryDirectory(prefix='report-window-',dir='/private/tmp') as tmp:
 root=Path(tmp);app=root/'verso-redesign';data=app/'data';data.mkdir(parents=True)
 script=root/'report.sh';script.write_text(new);collector=root/'collector.sh';collector.write_text("echo 'Hardware fixture'\n")
 (app/'verso-redesign.log.old').write_text('historical-private-line\n'*700)
 (app/'verso-redesign.log').write_text('current-private-line\n'*400)
 env={**os.environ,'VERSO_STORAGE_ROOT':str(root),'VERSO_DATA':str(data),'VERSO_COLLECTOR':str(collector)}
 for mode,expected in [('crash',300),('report',1002)]:
  path=subprocess.check_output(['sh',str(script),mode],env=env,text=True).strip();body=Path(path).read_text()
  if mode=='report':body=body.split('== 4. Logs',1)[1].split('== 5.',1)[0]
  else:body=body.split('== Last 300',1)[1]
  count=sum(line.startswith('record=')for line in body.splitlines())
  assert count==expected,(mode,count)
  assert 'historical-private-line'not in body and 'current-private-line'not in body
 receipt['bounded_windows']={'crash_current_input_records':300,'problem_input_records':1000,'problem_boundary_markers':2,'order':'old then current','oversized_record_projection_limit_bytes':16384}
receipt['limitations']=['Fixture parity is not complete arbitrary raw-log semantic equivalence.','Legacy free-form detail, unknown module symbols and source payload require owner decision for local privacy-reviewed export.','Safe Transfer retrieval/export remains I4.10.B; recognized header grants no trust.']
(OUT/'comparison.json').write_text(json.dumps(receipt,indent=2)+'\n')
print('PASS: 19 fault comparisons, actual original/current crash and problem report paths; security canaries absent')
