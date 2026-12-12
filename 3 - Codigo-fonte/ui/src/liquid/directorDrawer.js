function mountWave(doc){
  const win=doc.defaultView,canvas=doc.getElementById('wave-canvas')
  const ctx=canvas.getContext('2d')
  let w=0,theme,gradient,raf=0,resizeId=0
  function resize(){
    const width=canvas.clientWidth, mode=doc.documentElement.dataset.theme
    if(!width||width===w&&mode===theme)return
    w=width;theme=mode
    const dpr=Math.min(win.devicePixelRatio,2)
    canvas.width=Math.round(w*dpr);canvas.height=Math.round(34*dpr)
    ctx.setTransform(dpr,0,0,dpr,0,0)
    gradient=ctx.createLinearGradient(0,0,w,0)
    gradient.addColorStop(0,'#3b3bff00')
    gradient.addColorStop(.25,'#22d3ee85')
    gradient.addColorStop(.5,mode==='light'?'#017c76ce':'#5eead4c7')
    gradient.addColorStop(.75,'#38bdf885')
    gradient.addColorStop(1,'#3b3bff00')
  }
  function paint(t,amplitude){
    if(!gradient)return
    ctx.clearRect(0,0,w,34)
    ctx.strokeStyle=gradient
    for(let i=0;i<2;i++){
      ctx.beginPath()
      ctx.lineWidth=i?1:1.5
      ctx.globalAlpha=i?.45:.85
      for(let x=0;x<=w;x+=4){
        const n=x/w
        const y=17+Math.sin(n*(9+i*4)+t*(2.6-i*.8))*Math.cos(n*3.5-t*1.4)*Math.sin(n*Math.PI)*(i?6.09:10.5)*amplitude
        ctx.lineTo(x,y)
      }
      ctx.stroke()
    }
  }
  function tick(now){paint(now*.001,1);raf=win.requestAnimationFrame(tick)}
  const observer=new win.ResizeObserver(()=>{
    win.clearTimeout(resizeId)
    resizeId=win.setTimeout(resize,150)
  })
  observer.observe(canvas)
  function sync(open,animate){
    if(!open||!animate){
      win.cancelAnimationFrame(raf);raf=0
      if(open){resize();paint(0,.08)}
      return
    }
    if(!gradient||theme!==doc.documentElement.dataset.theme)resize()
    if(!raf)raf=win.requestAnimationFrame(tick)
  }
  return {sync,dispose(){
    observer.disconnect();win.cancelAnimationFrame(raf);win.clearTimeout(resizeId)
  }}
}

export function mountDrawer(doc){
  const get=id=>doc.getElementById(id)
  const wave=mountWave(doc),panel=get('progress-drawer'),toggle=get('btn-toggle-drawer')
  const list=get('steps-list'),log=get('log'),details=log.parentElement
  let open=false,active=false,tail=true,previous=[]
  const symbols={
    done:'<svg class="sf" viewBox="0 0 24 24" width="15" height="15"><circle cx="12" cy="12" r="9"/><path d="m8.8 12.2 2.2 2.2 4.4-4.6"/></svg>',
    running:'<span class="step-spinner"></span>',error:'!',paused:'…'
  }
  const text=(el,value)=>{if(el.textContent!==value)el.textContent=value}
  function setOpen(next){
    open=next
    panel.classList.toggle('open',open)
    panel.inert=!open
    toggle.setAttribute('aria-expanded',String(open))
    toggle.querySelector('span').textContent=open?'Ocultar progresso':'Ver progresso'
    wave.sync(open,active)
  }
  setOpen(false)
  toggle.onclick=()=>setOpen(!open)
  log.onscroll=()=>{tail=log.scrollHeight-log.clientHeight-log.scrollTop<24}
  details.ontoggle=()=>{if(details.open&&tail)log.scrollTop=log.scrollHeight}
  function update(data,animate){
    active=animate
    wave.sync(open,active)
    text(get('m-reuse'),data.reuse)
    text(get('m-creative'),data.distance)
    text(get('m-lufs'),data.lufs)
    const footer=doc.querySelector('.drawer-foot')
    footer.hidden=!data.footer
    text(footer,data.footer)
    data.rows.forEach((row,i)=>{
      let el=list.children[i]
      if(!el){
        el=doc.createElement('div')
        el.className='step-row'
        el.innerHTML='<span class="step-ind"></span><span class="step-text"><span class="step-name"></span><span class="step-summary"></span></span><time class="step-time tabular"></time>'
        list.append(el)
      }
      const current=i===data.rows.length-1&&!data.done
      const status=!current?'done':data.error?'error':data.paused?'paused':'running'
      if(el.dataset.status!==status){
        el.dataset.status=status
        el.classList.toggle('is-done',!current)
        el.classList.toggle('is-active',current)
        el.firstChild.innerHTML=symbols[status]
      }
      text(el.querySelector('.step-name'),row.label)
      text(el.querySelector('.step-summary'),row.summary)
      text(el.lastChild,row.time)
      el.title=row.summary
    })
    while(list.children.length>data.rows.length)list.lastChild.remove()
    const lines=data.log
    if(previous.length>lines.length||previous.some((line,i)=>line!==lines[i])){
      log.replaceChildren();previous=[]
    }
    details.hidden=!lines.length
    if(lines.length===previous.length)return
    const fragment=doc.createDocumentFragment()
    for(let i=previous.length;i<lines.length;i++){
      const el=doc.createElement('div')
      el.textContent=lines[i]
      fragment.append(el)
    }
    log.append(fragment); previous=lines
    if(tail&&open&&details.open)log.scrollTop=log.scrollHeight
  }
  return {update,close:()=>setOpen(false),dispose(){
    wave.dispose();toggle.onclick=log.onscroll=details.ontoggle=null
  }}
}
