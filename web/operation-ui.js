// Presentation only: cancellation stops starting new work. An in-flight remote
// request may already commit, so reconciliation is required, never fake rollback.
export function operationUI({onCancel}) {
  const dialog=document.getElementById('operation-dialog');
  const label=document.getElementById('progress-label');
  const elapsed=document.getElementById('operation-elapsed');
  const cancel=document.getElementById('operation-cancel');
  let started=0,timer,wake;
  const requestCancel=()=>{onCancel();cancel.disabled=true;cancel.querySelector('span').textContent='Stopping after the current request…';};
  cancel.addEventListener('click',requestCancel);
  dialog.addEventListener('cancel',event=>{event.preventDefault();requestCancel();});
  return {
    async start(text){
      label.textContent=text;started=Date.now();cancel.disabled=false;cancel.querySelector('span').textContent='Cancel operation';
      elapsed.textContent='Starting…';dialog.showModal();
      timer=setInterval(()=>{elapsed.textContent=`${Math.floor((Date.now()-started)/1000)} seconds elapsed`;},1000);
      try{wake=await navigator.wakeLock?.request('screen');}catch{/* Browsers can refuse; never make it a prerequisite. */}
    },
    stop(){clearInterval(timer);dialog.close();wake?.release().catch(()=>{});wake=null;}
  };
}
