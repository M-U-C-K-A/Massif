import subprocess,sys
P='crates/massif-format/src/partial.rs'; A='crates/massif-app/src/autosave.rs'
M={'crc':(P,"if self.held.is_some_and(|h| h.untouched(dim, level, pos, blob))\n            && let","if let",'an_edit_of_the_same_checksum'),
'parts':(P,"tiles.len() == level.len() && tiles.par_iter().all(|&(pos, _, len)| level.blob_len(pos) == len as usize)","tiles.len() == level.len()",'a_part_over_another'),
'damage':(P,"    how.check |= since + 1 >= CHECK_EVERY;\n","    how.check |= since > u32::MAX - 2;\n",'what_the_disk_damaged'),
'sync':(P,"    if in_place {\n        disk.sync()?;\n    }\n    let mut written","    let mut written",'a_header_not_synced'),
'replaced':(P,"if disk::still_at(&old.src.file, path) {","if disk::still_at(&old.src.file, path) || path.exists() {",'a_file_replaced'),
'lock':(P,"0 => disk::unlock(to_path)","0 if to_path.exists() => Ok(()),\n            0 => disk::unlock(to_path)",'a_locked_file'),
'spare':(A,"            && self.current.as_ref().is_none_or(|b| b.file != file)\n","",'a_backup_over_the_spare_file'),
'full':(A,"if massif_format::is_full(e) &&","if massif_format::is_full(e) && spare.is_relative() &&",'a_full_disk_costs'),}
bad=0
for n in sys.argv[1:]:
    p,a,b,t=M[n]; s=open(p).read(); assert s.count(a)==1,n
    open(p,'w').write(s.replace(a,b))
    c=['cargo','test','-p','massif-format','--lib','--',t] if p==P else ['cargo','test','-p','massif-app','--',t]
    r=subprocess.run(c,capture_output=True,text=True); out=r.stdout+r.stderr
    ok='test result: FAILED' in out; bad+=not ok
    print('MUTANT',n,'caught' if ok else 'NOT CAUGHT', [l for l in out.splitlines() if 'panicked' in l or l.startswith('error')][:2],flush=True)
    open(p,'w').write(s)
sys.exit(bad>0)
