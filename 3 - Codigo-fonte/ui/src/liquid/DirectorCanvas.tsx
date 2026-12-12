import { memo, useLayoutEffect, useRef } from 'react'

// Uma única fonte de quadros para chuva e onda. Dimensões só mudam no resize.
export const DirectorCanvas = memo(function DirectorCanvas({expanded, running, pct}:{
  expanded:boolean; running:boolean; pct:number
}) {
  const rain = useRef<HTMLCanvasElement>(null)
  const tint = useRef(0)
  useLayoutEffect(()=>{tint.current=pct},[pct])
  useLayoutEffect(()=>{
    const canvas=rain.current!
    const wave=canvas.closest('dialog')!.querySelector<HTMLCanvasElement>('.ds-wave')!
    const ctx=canvas.getContext('2d'), line=wave.getContext('2d')
    if(!ctx||!line)return
    const root=document.documentElement
    const reduce=matchMedia('(prefers-reduced-motion: reduce)')
    const drops=Array.from({length:38},(_,i)=>[i*.618%1,i*.3819%1,36+i*13%60,6+i%10])
    let id=0,last=0,elapsed=0,w=0,h=0,width=0
    function resize(){
      const dpr=Math.min(2,devicePixelRatio)
      w=canvas.clientWidth;h=canvas.clientHeight;width=wave.clientWidth
      for(const el of [canvas,wave]){
        el.width=Math.round(el.clientWidth*dpr);el.height=Math.round(el.clientHeight*dpr)
        el.getContext('2d')!.setTransform(dpr,0,0,dpr,0,0)
      }
    }
    function paint(now:number){
      id=requestAnimationFrame(paint)
      if(now-last<(expanded?15.8:32))return
      elapsed+=Math.min(50,now-last)/1000;last=now
      ctx!.clearRect(0,0,w,h)
      ctx!.beginPath()
      for(const [u,v,speed,len] of drops){
        const y=(h*v+elapsed*speed)%(h+20)-10,x=(u*w-y*.24+w+20)%(w+20)
        ctx!.moveTo(x,y);ctx!.lineTo(x-2.5,y+len)
      }
      ctx!.strokeStyle='rgba(145,212,255,.17)';ctx!.lineWidth=.7;ctx!.stroke()
      if(!expanded||!width)return
      line!.clearRect(0,0,width,36)
      for(let i=0;i<3;i++){
        line!.beginPath()
        line!.strokeStyle='hsla('+(218-tint.current*.56+i*10)+',88%,60%,'+(.78-i*.22)+')'
        for(let x=0;x<=width;x+=3){
          const p=x/width,amp=Math.sin(p*Math.PI)**2*(6+4*Math.cos(elapsed*2+i))
          line!.lineTo(x,18+amp*Math.sin(p*(11+i)+elapsed*(2+i*.5)+i*2))
        }
        line!.stroke()
      }
    }
    function sync(){
      cancelAnimationFrame(id)
      if(!running||document.hidden||reduce.matches||root.matches('.still,.window-minimized')){
        ctx!.clearRect(0,0,w,h);line!.clearRect(0,0,width,36);return
      }
      last=performance.now();id=requestAnimationFrame(paint)
    }
    const observer=new ResizeObserver(resize)
    observer.observe(canvas);observer.observe(wave)
    const state=new MutationObserver(sync)
    state.observe(root,{attributes:true,attributeFilter:['class']})
    document.addEventListener('visibilitychange',sync);reduce.addEventListener('change',sync)
    resize();sync()
    return ()=>{
      observer.disconnect();state.disconnect();cancelAnimationFrame(id)
      document.removeEventListener('visibilitychange',sync);reduce.removeEventListener('change',sync)
    }
  },[running,expanded])
  return <canvas className="ds-rain" ref={rain} aria-hidden/>
})
