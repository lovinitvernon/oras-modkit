const $=id=>document.getElementById(id);const q=$('q'),k=$('k'),c=$('c'),n=$('n');
const rows=[...document.querySelectorAll('table.f tbody tr')];
function f(){if(!q)return;const t=q.value.toLowerCase();let v=0;for(const r of rows){const ok=(!t||r.dataset.s.includes(t))&&(!k||!k.value||r.dataset.k===k.value)&&(!c||!c.value||r.dataset.c===c.value);r.hidden=!ok;if(ok)v++}if(n)n.textContent=v+' of '+rows.length}
[q,k,c].forEach(e=>e&&e.addEventListener('input',f));f();
document.querySelectorAll('th').forEach(th=>th.addEventListener('click',()=>{const i=th.cellIndex,tb=th.closest('table').tBodies[0];const d=th.dataset.d=th.dataset.d==='1'?'-1':'1';
[...tb.rows].sort((a,b)=>a.cells[i].textContent.localeCompare(b.cells[i].textContent,undefined,{numeric:true})*d).forEach(r=>tb.appendChild(r))}));
