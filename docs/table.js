const q=document.getElementById('q'),k=document.getElementById('k'),c=document.getElementById('c'),n=document.getElementById('n');
const rows=[...document.querySelectorAll('tbody tr')];
function f(){const t=q.value.toLowerCase();let v=0;for(const r of rows){const ok=(!t||r.dataset.s.includes(t))&&(!k.value||r.dataset.k===k.value)&&(!c.value||r.dataset.c===c.value);r.hidden=!ok;if(ok)v++}n.textContent=v+' of '+rows.length+' entries'}
[q,k,c].forEach(e=>e.addEventListener('input',f));f();
document.querySelectorAll('th').forEach((th,i)=>th.addEventListener('click',()=>{const tb=th.closest('table').tBodies[0];const d=th.dataset.d=th.dataset.d==='1'?'-1':'1';
[...tb.rows].sort((a,b)=>a.cells[i].textContent.localeCompare(b.cells[i].textContent,undefined,{numeric:true})*d).forEach(r=>tb.appendChild(r))}));
