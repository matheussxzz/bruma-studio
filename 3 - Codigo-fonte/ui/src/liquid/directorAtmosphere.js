// Each instance owns its canvas, listeners and two independent animation clocks.
export function mountAtmosphere(frame) {
  const doc = frame.contentDocument, win = frame.contentWindow
  const root = frame.ownerDocument.documentElement
  const host = doc.documentElement
  const media = ['motion','transparency'].map(pref => win.matchMedia('(prefers-reduced-'+pref+': reduce)'))
  const canvas = doc.getElementById('rain-canvas'), ctx = canvas.getContext('2d')
  const card = doc.getElementById('glass-card'), light = card.querySelector('.card-specular')
  const layers = Array.from({length:3}, () => ({
    drops:Array.from({length:18}, () => ({
      x:Math.random(), y:Math.random(), speed:.28+Math.random()*.36, length:14+Math.random()*24
    }))
  }))
  let w,h,last,rain=0,shine=0,x=330,y=120,tx=x,ty=y,theme,active=false
  const api = {motion:false, onChange:null, run, dispose}
  function resize(){
    const dpr=Math.min(win.devicePixelRatio||1,1.5)
    w=win.innerWidth; h=win.innerHeight
    canvas.width=Math.round(w*dpr); canvas.height=Math.round(h*dpr)
    ctx.setTransform(dpr,0,0,dpr,0,0)
    ctx.lineWidth=.85
  }
  function paint(t){
    const dt=Math.min(.05,(t-last)/1000)
    last=t
    ctx.clearRect(0,0,w,h)
    for(let i=0;i<layers.length;i++){
      const layer=layers[i]
      ctx.beginPath()
      ctx.strokeStyle=layer.color
      for(let j=0;j<layer.drops.length;j++){
        const d=layer.drops[j]
        d.x-=.14*d.speed*dt; d.y+=d.speed*dt
        if(d.x<-.06)d.x=1.06
        if(d.y>1.06){d.y=-.06;d.x=Math.random()*1.1}
        const px=d.x*w,py=d.y*h
        ctx.moveTo(px,py);ctx.lineTo(px-.16*d.length,py+d.length)
      }
      ctx.stroke()
    }
    rain=win.requestAnimationFrame(paint)
  }
  function follow(){
    x+=(tx-x)*.14;y+=(ty-y)*.14
    light.style.transform='translate3d('+(x-280)+'px,'+(y-280)+'px,0)'
    shine=Math.abs(tx-x)<.15&&Math.abs(ty-y)<.15?0:win.requestAnimationFrame(follow)
  }
  function move(e){
    if(!active||!api.motion||root.dataset.shine==='false')return
    const r=card.getBoundingClientRect()
    tx=e.clientX-r.left;ty=e.clientY-r.top
    light.style.opacity='1'
    if(!shine)shine=win.requestAnimationFrame(follow)
  }
  function leave(){
    light.style.opacity='0'
    win.cancelAnimationFrame(shine);shine=0
  }
  function run(running){
    active=running
    if(api.motion&&active){
      if(!rain){last=win.performance.now();rain=win.requestAnimationFrame(paint)}
    }else{
      win.cancelAnimationFrame(rain);rain=0;leave()
      ctx.clearRect(0,0,w,h)
    }
  }
  function sync(){
    const d=root.dataset
    const opaque=d.opaque==='true'||(d.directorSystem==='true'&&media[1].matches)
    api.motion=!(doc.hidden||frame.ownerDocument.hidden||root.matches('.still,.window-minimized')||opaque||media[0].matches||d.motion==='false')
    const classes=doc.body.classList
    classes.toggle('reduced-transparency',opaque)
    classes.toggle('reduced-motion',!api.motion)
    classes.toggle('no-rim',d.rim==='false')
    classes.toggle('no-specular',d.shine==='false')
    if(d.shine==='false')leave()
    host.dataset.atmosphere=!localStorage.getItem('sky18')||d.atmosphere==='nordic'?'bruma':d.atmosphere||'bruma'
    if(theme!==d.theme||!theme){
      theme=d.theme||'dark'
      host.dataset.theme=theme
      const colors=theme==='light'?['#0c54600c','#0c546012','#0c546019']:['#baf0f410','#baf0f418','#baf0f422']
      layers.forEach((layer,i)=>layer.color=colors[i])
    }
    host.style.setProperty('--glass-blur',(localStorage.getItem('blur18')??22)+'px')
    host.style.setProperty('--glass-alpha',String(Number(localStorage.getItem('alpha18')??56)/100))
    run(active)
    api.onChange?.()
  }
  const observer=new MutationObserver(sync)
  observer.observe(root,{attributes:true,attributeFilter:['class','data-theme','data-atmosphere','data-motion','data-opaque','data-rim','data-shine','data-director-system','style']})
  media.forEach(m=>m.addEventListener('change',sync))
  doc.addEventListener('visibilitychange',sync)
  win.addEventListener('resize',resize)
  card.addEventListener('pointermove',move)
  card.addEventListener('pointerleave',leave)
  resize();sync()
  function dispose(){
    observer.disconnect()
    media.forEach(m=>m.removeEventListener('change',sync))
    doc.removeEventListener('visibilitychange',sync)
    win.removeEventListener('resize',resize)
    card.removeEventListener('pointermove',move)
    card.removeEventListener('pointerleave',leave)
    run(false)
  }
  return api
}
