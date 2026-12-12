// Percentage is a pipeline measurement. The eight capsules divide the scale,
// not the event history (which can include retries and optional stages).
export function mountProgress(doc) {
  const win=doc.defaultView
  const track=doc.getElementById('segments-track')
  const tip=doc.getElementById('seg-tooltip')
  const aurora=doc.getElementById('aurora-end')
  const percent=doc.getElementById('percent-val')
  const parts=Array.from({length:8},(_,i)=>{
    const segment=doc.createElement('span')
    segment.className='segment-btn'
    segment.innerHTML='<span class="seg-fill"><span class="seg-shimmer"></span><span class="seg-tip"></span></span>'
    segment.onpointerenter=()=>{
      const rect=segment.getBoundingClientRect()
      const format=n=>String(n*12.5).replace('.',',')
      tip.textContent=format(i)+'–'+format(i+1)+'% · '+(segment.classList.contains('is-active')?stage:i<visual*8?'Concluído':'Pendente')
      tip.style.left=Math.max(135,Math.min(win.innerWidth-135,rect.left+rect.width/2))+'px'
      tip.style.top=Math.max(4,rect.top-36)+'px'
      tip.classList.add('visible')
    }
    segment.onpointerleave=()=>tip.classList.remove('visible')
    track.append(segment)
    return segment.firstElementChild
  })
  let visual=0,target=0,id=0,last=0,stage='',shown=-1
  function draw(){
    for(let i=0;i<8;i++){
      const fill=parts[i],p=Math.max(0,Math.min(1,visual*8-i))
      const value='scaleX('+p+')'
      if(fill.dataset.scale===value)continue
      fill.dataset.scale=value
      fill.style.transform=value
      fill.parentElement.classList.toggle('is-complete',p===1)
      fill.parentElement.classList.toggle('is-active',p>0&&p<1)
    }
    aurora.style.opacity=String(visual)
    const n=Math.floor(visual*100+1e-9)
    if(n!==shown){shown=n;percent.textContent=n+'%'}
  }
  function advance(t){
    const dt=Math.max(0,Math.min(.05,(t-last)/1000))
    last=t
    visual+=Math.min(Math.max(1/16,(target-visual)*1.45)*dt,(target-visual)*(1-Math.exp(-dt*10)))
    if(target-visual<.0005){visual=target;id=0}
    else id=win.requestAnimationFrame(advance)
    draw()
  }
  function update(data,animate){
    stage=data.stage
    target=data.pct/100
    track.setAttribute('aria-valuenow',String(data.pct))
    track.setAttribute('aria-valuetext',stage+' · '+data.pct+'%')
    if(!animate||target<=visual||data.done){
      win.cancelAnimationFrame(id);id=0;visual=target;draw()
    }else if(!id){
      last=win.performance.now()
      id=win.requestAnimationFrame(advance)
    }
  }
  return {update,dispose(){
    win.cancelAnimationFrame(id)
    for(const fill of parts)fill.parentElement.onpointerenter=fill.parentElement.onpointerleave=null
    track.replaceChildren()
  }}
}

export function mountHeader(doc) {
  const win=doc.defaultView
  const get=id=>doc.getElementById(id)
  const shell=get('card-shell'),clock=get('elapsed-timer'),desc=doc.querySelector('.project-desc')
  let interval=0,started,complete=false
  function time(){
    const seconds=Math.floor(Math.max(0,Date.now()-started)/1000)
    clock.textContent=Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0')
  }
  function morph(el,text,motion){
    if(el.textContent===text)return
    el.getAnimations().forEach(animation=>animation.cancel())
    el.textContent=text
    if(motion)el.animate([{opacity:0,transform:'translate3d(0,6px,0)'},{opacity:1,transform:'translate3d(0,0,0)'}],
      {duration:340,easing:'cubic-bezier(.22,1,.36,1)'})
  }
  function update(data,motion){
    const running=!data.done&&!data.error
    if(started!==data.start){started=data.start;time()}
    if(!running||doc.hidden){win.clearInterval(interval);interval=0}
    else if(!interval){time();interval=win.setInterval(time,1000)}
    if(desc.textContent!==data.title)desc.textContent=desc.title=data.title
    const state=data.error?'error':data.done?'done':data.cancelling?'canceled':data.paused?'paused':'running'
    for(const name of ['done','paused','error','canceled'])shell.classList.toggle('is-'+name,name===state)
    morph(get('stage-title-text'),data.stage,motion)
    morph(get('status-text'),data.detail,motion)
    get('status-text').title=data.detail
    const path=data.error?'M12 7v6m0 4h.01':data.cancelling?'M8 8l8 8m0-8-8 8':data.done||/^aprovad/i.test(data.detail)?'M8 12l3 3 5-6':''
    const d=path?'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 '+path:'M12 3l-2 5-5 2 5 2 2 5 2-5 5-2-5-2Z'
    const icon=get('status-icon')
    if(icon.dataset.path!==d){
      icon.dataset.path=d
      icon.innerHTML='<svg class="sf" viewBox="0 0 24 24" width="15" height="15"><path d="'+d+'"/></svg>'
    }
    shell.classList.toggle('preview',data.done&&data.playing)
    get('eq-bars').classList.toggle('hidden-morph',!!((data.done&&!data.playing)||data.error))
    get('done-check').classList.toggle('visible',data.done&&!data.playing)
    if(data.done&&!complete&&motion){
      get('ripple-ring').classList.add('burst')
      get('icon-squircle').classList.add('pop')
    }
    complete=data.done
    shell.classList.add('entered')
  }
  return {update,dispose(){win.clearInterval(interval)}}
}
