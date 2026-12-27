import subprocess,os
R='/home/user/vfs-s5/'; P=R+'crates/vfs-airport/src/kit_procedural.rs'; W=R+'crates/vfs-world/src/windsocks.rs'; K=R+'crates/vfs-app/src/kit.rs'; X=R+'xtask/src/windsocks.rs'; M=R+'crates/vfs-model/src/pass.rs'; A=R+'crates/vfs-app/src/main.rs'
B=[(P,'on a runway','obstacles.min_runway_strip_clearance(&foot) > 0.0','true'),
(P,'on a taxiway or an apron','obstacles.min_pavement_clearance(&foot) > 0.0','true'),
(P,'in a building','obstacles.min_building_clearance(&foot) > 0.0','true'),
(P,"the map's lit=no is forgotten",'let lit = sock.lit != Some(false);','let lit = true;'),
(P,'an unlit airport lights it','if airport.unlit() {','if false {'),
(P,'a guess at a featured airport','let guess = !is_featured_airport(&airport.icao);','let guess = true;'),
(P,'no guess where none is left','if windsocks.is_empty() && guess {','if mapped.is_empty() && guess {'),
(P,'a guess beside the real ones','if windsocks.is_empty() && guess {','if guess {'),
(P,'the beacon keeps clear of the first only','if windsocks.iter().any(|ws|','if windsocks.iter().take(1).any(|ws|'),
(W,'a wide net for the latitude','let margin = NEAR_M / 6.3e6;','let margin = 0.0;'),
(W,'the 180th meridian','(around - turn * (around / turn).round())','around'),
(W,'past the end','let along = along.clamp(0.0, 1.0);',''),
(W,'a node twice','w[0].node < w[1].node','w[0].node <= w[1].node'),
(W,'south of the equator, near it','let sign = if v < 0 { "-" } else { "" };','let sign = if v <= -10_000_000 { "-" } else { "" };'),
(X,'a sculpture is kept','if tag("tourism").is_some() {','if false {'),
(X,'any tag means lit','Some("yes") => Some(true),','Some(_) => Some(true),'),
(K,'the wind forgets a mapped one','|| self.id.starts_with(MAPPED_WINDSOCK)',''),
(K,'it takes buildings away',' && !fp.id.starts_with(MAPPED_WINDSOCK)',''),
(K,'every structure gets the first file','match assets.get(&glb_path) {','match assets.values().next() {'),
(M,'the first model instead of the one asked for','let (pass, error) = Self::with_setup(gpu, setup, asset);','let _ = asset;\n        let (pass, error) = Self::with_setup(gpu, setup, Arc::clone(&self.asset));')]
T={P:('vfs-airport',['--lib','kit']),W:('vfs-world',['--lib','windsocks::']),X:('xtask',['--bins','windsocks::']),K:('vfs-app',['--bins','kit::']),M:('vfs-model',['--lib','another'])}
E=dict(os.environ,CARGO_TARGET_DIR='/home/user/vfs-target/s5'); left=0
for f,n,a,b in B:
    s=open(f).read(); assert s.count(a)==1,(n,s.count(a)); open(f,'w').write(s.replace(a,b))
    try:
        p,(k,t)=T[f]; r=subprocess.run(['nice','cargo','test','-p',p,k,'--locked',t],cwd=R,env=E,capture_output=True,text=True); o=r.stdout+r.stderr
        bad=[l.split()[1].split('::')[-1] for l in o.splitlines() if l.startswith('test ') and 'FAILED' in l]
        print(n,'|','DOES NOT BUILD' if 'could not compile' in o else bad or 'NOT CAUGHT',flush=True); left+=not bad
    finally: open(f,'w').write(s)
print('not caught',left); subprocess.run(['touch',P,W,K,X,M])
