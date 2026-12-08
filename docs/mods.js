const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const GAME={as:'Alpha Sapphire',or:'Omega Ruby',both:'AS + OR'};
let all=[],warnText={},kind='',game='';
function card(m){
  if(m.status==='coming_soon')return `<section class="mod soon"><h3><a href="${esc(m.url)}">${esc(m.repo)}</a></h3><p class="muted">Coming soon: no release yet.</p></section>`;
  if(m.status!=='ok')return `<section class="mod bad"><h3><a href="${esc(m.url)}">${esc(m.repo)}</a></h3><p class="muted">Bad package: ${esc(m.reason)}</p></section>`;
  const w=(m.warnings||[]);
  return `<section class="mod"><h3>${esc(m.name)}</h3>
<p class="meta">Version ${esc(m.version)} by ${esc(m.author)} · ${esc(GAME[m.game]||m.game)}${m.license?' · '+esc(m.license):''}</p>
<p class="tags">${(m.types||[]).map(t=>`<span class="tag">${esc(t)}</span>`).join('')}${w.map(x=>`<span class="tag warn">${esc(x.replace(/_/g,' '))}</span>`).join('')}</p>
${m.description?`<p>${esc(m.description)}</p>`:''}
${w.length?`<ul class="warns">${w.map(x=>`<li>${esc(warnText[x]||x)}</li>`).join('')}<li>Community mods are not reviewed by anyone.</li></ul>`:'<ul class="warns"><li>Community mods are not reviewed by anyone.</li></ul>'}
${(m.dependencies||[]).length?`<p class="muted">Needs: ${m.dependencies.map(esc).join(', ')}</p>`:''}
<p class="links"><a href="${esc(m.url)}">Source</a> · <a href="${esc(m.release_url)}">Release ${esc(m.release)}</a> · <a href="${esc(m.download)}">Download .zip</a> <span class="muted">(${(m.size/1024).toFixed(0)} KB)</span></p></section>`;
}
function show(){
  const q=document.getElementById('q').value.toLowerCase();
  const list=all.filter(m=>(!kind||(m.types||[]).includes(kind))&&(!game||m.game===game||m.game==='both')&&
    (!q||[m.name,m.author,m.id,m.description,m.repo].join(' ').toLowerCase().includes(q)));
  document.getElementById('list').innerHTML=list.map(card).join('')||'<p class="muted">No mods match.</p>';
}
document.querySelectorAll('.filters button').forEach(b=>b.addEventListener('click',()=>{
  const g=b.dataset.group;document.querySelectorAll(`.filters button[data-group="${g}"]`).forEach(x=>x.classList.toggle('on',x===b));
  if(g==='kind')kind=b.dataset.v;else game=b.dataset.v;show();}));
document.getElementById('q').addEventListener('input',show);
fetch('hub/resolved.json',{cache:'no-cache'}).then(r=>r.json()).then(d=>{
  all=(d.mods||[]).sort((a,b)=>(a.status!=='ok')-(b.status!=='ok')||String(a.name||a.repo).localeCompare(b.name||b.repo));
  warnText=d.warnings||{};
  const n=all.filter(m=>m.status==='ok').length;
  document.getElementById('count').textContent=n?`${n} mod${n===1?'':'s'} listed${d.updated?', checked '+new Date(d.updated).toLocaleString():''}.`:'No mods listed yet. Be the first: submit yours.';
  show();
}).catch(()=>{document.getElementById('count').textContent='Could not load the list.';});
