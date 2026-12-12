// @ts-nocheck
export function mountSky(){
const $=id=>document.getElementById(id)
const ui={theme:'dark',wallpaper:'tahoe'}
      function seededRand(seed) {
        let s = (seed >>> 0) || 1;
        return () => {
          s = (s * 1664525 + 1013904223) >>> 0;
          return s / 4294967296;
        };
      }
      const WALL_PALETTES = {
        tahoe: {
          dark: ['#071226', '#0d3b7a', '#1b78b8', '#38bdf8', '#091933'],
          light: ['#edf4fc', '#cfe4fb', '#a9d3f8', '#dbeafe', '#f4f8fd']
        },
        nordic: {
          dark: ['#09171c', '#163f4c', '#2b6f7e', '#6cbec7', '#0b1e24'],
          light: ['#eef5f6', '#cde3e6', '#b7d6db', '#e2eff1', '#f4f9fa']
        },
        cabin: {
          dark: ['#0d101d', '#1f2847', '#353e63', '#a66d3b', '#101320'],
          light: ['#f5f1ec', '#e3d9ce', '#cfd6e6', '#efe5d8', '#f7f5f2']
        },
        graphite: {
          dark: ['#111318', '#252932', '#3a404d', '#5c6475', '#15181e'],
          light: ['#f2f3f5', '#dfe2e7', '#cfd4dc', '#e8eaee', '#f6f7f9']
        }
      };

      const wpCanvas = $('wallpaper-canvas');
      const wpCtx = wpCanvas.getContext('2d');
      let wpW = 0, wpH = 0;

      function resizeWallpaper() {
        wpW = Math.max(320, Math.floor(window.innerWidth / 2));
        wpH = Math.max(200, Math.floor(window.innerHeight / 2));
        wpCanvas.width = wpW;
        wpCanvas.height = wpH;
      }

      function drawWallpaper(timeMs) {
        const t = timeMs * 0.00011;
        const pal = WALL_PALETTES[ui.wallpaper][ui.theme];

        const base = wpCtx.createLinearGradient(0, 0, wpW, wpH);
        base.addColorStop(0, pal[0]);
        base.addColorStop(0.55, pal[1]);
        base.addColorStop(1, pal[4]);
        wpCtx.fillStyle = base;
        wpCtx.fillRect(0, 0, wpW, wpH);

        const blobs = [
          { x: 0.28 + Math.sin(t * 1.1) * 0.14, y: 0.24 + Math.cos(t * 0.9) * 0.12, r: 0.62, c: pal[2], a: ui.theme === 'dark' ? 0.56 : 0.68 },
          { x: 0.76 + Math.cos(t * 0.8) * 0.12, y: 0.32 + Math.sin(t * 1.2) * 0.14, r: 0.56, c: pal[3], a: ui.theme === 'dark' ? (ui.wallpaper === 'cabin' ? 0.28 : 0.42) : 0.62 },
          { x: 0.52 + Math.sin(t * 0.6 + 2) * 0.18, y: 0.84 + Math.cos(t * 0.7) * 0.10, r: 0.66, c: pal[1], a: ui.theme === 'dark' ? 0.65 : 0.55 },
          { x: 0.14 + Math.cos(t * 0.5 + 1) * 0.10, y: 0.76 + Math.sin(t * 0.8) * 0.10, r: 0.48, c: pal[3], a: ui.theme === 'dark' ? 0.22 : 0.45 }
        ];

        for (const b of blobs) {
          const cx = b.x * wpW;
          const cy = b.y * wpH;
          const rad = b.r * Math.max(wpW, wpH);
          const g = wpCtx.createRadialGradient(cx, cy, 0, cx, cy, rad);
          g.addColorStop(0, b.c);
          g.addColorStop(1, 'transparent');
          wpCtx.save();
          wpCtx.globalAlpha = b.a;
          wpCtx.fillStyle = g;
          wpCtx.fillRect(0, 0, wpW, wpH);
          wpCtx.restore();
        }
      }

      function drawLcdArt() {
        const c = $('lcd-art');
        const ctx = c.getContext('2d');
        const g = ctx.createLinearGradient(0, 0, 60, 60);
        g.addColorStop(0, '#0f2744');
        g.addColorStop(0.55, '#1d5278');
        g.addColorStop(1, '#09131f');
        ctx.fillStyle = g;
        ctx.fillRect(0, 0, 60, 60);

        // Reflexo quente distante de cabana
        const glow = ctx.createRadialGradient(44, 42, 2, 44, 42, 26);
        glow.addColorStop(0, 'rgba(255, 196, 128, 0.72)');
        glow.addColorStop(1, 'rgba(255, 196, 128, 0)');
        ctx.fillStyle = glow;
        ctx.fillRect(0, 0, 60, 60);

        // Gotículas no vidro
        const rnd = seededRand(42);
        for (let i = 0; i < 24; i++) {
          const x = rnd() * 54 + 3;
          const y = rnd() * 54 + 3;
          const r = rnd() * 2.4 + 0.8;
          ctx.fillStyle = `rgba(210, 238, 255, ${0.28 + rnd() * 0.45})`;
          ctx.beginPath();
          ctx.arc(x, y, r, 0, Math.PI * 2);
          ctx.fill();
        }
      }
function refresh(){
if(document.documentElement.classList.contains('window-minimized'))return
ui.theme=document.documentElement.dataset.mode||'dark'
ui.wallpaper=['tahoe','nordic','cabin','graphite'][Number(document.documentElement.dataset.sky)]||'tahoe'
resizeWallpaper();drawWallpaper(performance.now());drawLcdArt()
}
const obs=new MutationObserver(refresh)
obs.observe(document.documentElement,{attributes:true,attributeFilter:['data-mode','data-sky']})
window.addEventListener('resize',refresh)
let timer
function run(){
 clearInterval(timer)
 if(document.documentElement.classList.contains('window-minimized'))return
 refresh()
 timer=setInterval(()=>{if(!document.hidden&&!matchMedia('(prefers-reduced-motion: reduce)').matches&&!document.querySelector('#btn-play[aria-pressed=true]'))drawWallpaper(performance.now())},200)
}
document.addEventListener('bruma-window-visibility',run)
run()
return ()=>{document.removeEventListener('bruma-window-visibility',run);clearInterval(timer);obs.disconnect();window.removeEventListener('resize',refresh)}
}