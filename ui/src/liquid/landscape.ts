      function seeded(n:number) {
        let s = (n >>> 0) || 1;
        return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296);
      }

      function drawPine(ctx:CanvasRenderingContext2D,x:number,y:number,h:number,w:number,color:string) {
        ctx.fillStyle = color;
        ctx.beginPath();
        ctx.moveTo(x, y - h);
        const tiers = 5;
        for (let i = 1; i <= tiers; i++) {
          const t = i / tiers;
          const tw = w * t * 0.55;
          const ty = y - h + h * t;
          ctx.lineTo(x + tw, ty);
          if (i < tiers) ctx.lineTo(x + tw * 0.42, ty - h * 0.055);
        }
        ctx.lineTo(x - w * 0.55, y);
        for (let i = tiers - 1; i >= 1; i--) {
          const t = i / tiers;
          const tw = w * t * 0.55;
          const ty = y - h + h * t;
          ctx.lineTo(x - tw * 0.42, ty - h * 0.055);
          ctx.lineTo(x - tw, ty);
        }
        ctx.closePath();
        ctx.fill();
      }
      export function paint(heroStatic:HTMLCanvasElement,w:number,h:number) {
        
        const pad = 18;
        heroStatic.width = w + pad * 2;
        heroStatic.height = h + pad * 2;
        const c = heroStatic.getContext('2d')!;
        const W = heroStatic.width, H = heroStatic.height;

        // Céu tempestuoso azul-profundo à esquerda -> nuvens ciano-glacial luminosas à direita
        const sky = c.createLinearGradient(0, 0, W, H * 0.72);
        sky.addColorStop(0, '#071525');
        sky.addColorStop(0.32, '#102B46');
        sky.addColorStop(0.62, '#1D4E75');
        sky.addColorStop(0.84, '#4E9EC7');
        sky.addColorStop(1, '#8AD0EE');
        c.fillStyle = sky;
        c.fillRect(0, 0, W, H);

        // Clarão suave de nuvens no quadrante superior direito
        const cloudGlow = c.createRadialGradient(W * 0.85, H * 0.12, 10, W * 0.82, H * 0.18, W * 0.38);
        cloudGlow.addColorStop(0, 'rgba(216, 246, 255, 0.86)');
        cloudGlow.addColorStop(0.45, 'rgba(116, 198, 232, 0.36)');
        cloudGlow.addColorStop(1, 'transparent');
        c.fillStyle = cloudGlow;
        c.fillRect(0, 0, W, H);

        // Nuvens suaves
        const rnd = seeded(77);
        for (let i = 0; i < 18; i++) {
          const cx = rnd() * W, cy = rnd() * H * 0.42, rx = 90 + rnd() * 180;
          const cg = c.createRadialGradient(cx, cy, 4, cx, cy, rx);
          const bright = cx > W * 0.55;
          cg.addColorStop(0, bright ? 'rgba(220,245,255,0.22)' : 'rgba(6,18,32,0.34)');
          cg.addColorStop(1, 'transparent');
          c.fillStyle = cg;
          c.fillRect(cx - rx, cy - rx * 0.45, rx * 2, rx * 0.9);
        }

        // Cadeias montanhosas alpinas
        function mountain(pts:number[][], fill:string|CanvasGradient, snow:boolean) {
          c.fillStyle = fill;
          c.beginPath();
          c.moveTo(0, H);
          pts.forEach(([px, py]) => c.lineTo(px * W, py * H));
          c.lineTo(W, H);
          c.closePath();
          c.fill();
          if (snow) {
            c.strokeStyle = 'rgba(212, 240, 255, 0.24)';
            c.lineWidth = 1.5;
            c.beginPath();
            pts.forEach(([px, py], i) => i ? c.lineTo(px * W, py * H + 2) : c.moveTo(px * W, py * H + 2));
            c.stroke();
          }
        }

        // Montanha distante direita
        mountain([[0,0.46],[0.18,0.28],[0.36,0.38],[0.48,0.12],[0.62,0.26],[0.75,0.16],[0.88,0.06],[1,0.14]], '#26587D', true);
        // Montanha média central (pico alpino principal)
        const m2 = c.createLinearGradient(0, 0, W, H);
        m2.addColorStop(0, '#0C2136'); m2.addColorStop(0.55, '#193F60'); m2.addColorStop(1, '#2D678F');
        mountain([[0,0.52],[0.12,0.34],[0.27,0.41],[0.42,0.05],[0.54,0.28],[0.66,0.39],[0.78,0.19],[0.91,0.31],[1,0.22]], m2, true);

        // Névoa de vale intermediária
        const mist1 = c.createLinearGradient(0, H * 0.25, 0, H * 0.85);
        mist1.addColorStop(0, 'rgba(130, 200, 232, 0)');
        mist1.addColorStop(0.55, 'rgba(138, 204, 234, 0.34)');
        mist1.addColorStop(1, 'rgba(12, 32, 52, 0.15)');
        c.fillStyle = mist1;
        c.fillRect(0, 0, W, H);

        // Encosta arborizada esquerda
        mountain([[0,0.32],[0.22,0.46],[0.46,0.68],[0.64,0.82],[1,0.88]], '#0B2034', false);
        for (let i = 0; i < 42; i++) {
          const t = i / 42;
          const tx = t * W * 0.56;
          const ty = (0.34 + t * 0.44) * H + (rnd() - 0.5) * 14;
          drawPine(c, tx, ty + 18, 28 + rnd() * 34, 14 + rnd() * 14, '#091A2B');
        }

        // Segunda camada de neblina diagonal no vale
        const mist2 = c.createLinearGradient(W * 0.25, H * 0.45, W * 0.78, H * 0.92);
        mist2.addColorStop(0, 'rgba(148, 212, 238, 0.28)');
        mist2.addColorStop(0.5, 'rgba(176, 226, 246, 0.42)');
        mist2.addColorStop(1, 'rgba(120, 190, 220, 0.08)');
        c.fillStyle = mist2;
        c.fillRect(0, H * 0.4, W, H * 0.6);

        // Colina direita onde fica a cabana (~x: 82%, y: 65%)
        const hill = c.createLinearGradient(W * 0.5, H * 0.55, W, H);
        hill.addColorStop(0, '#0C2539'); hill.addColorStop(0.6, '#0F2E46'); hill.addColorStop(1, '#071726');
        mountain([[0.38,1],[0.58,0.80],[0.76,0.63],[0.86,0.60],[1,0.68]], hill, false);

        // Pinheiros subindo a colina direita (deixando clareira para a cabana em 0.82)
        for (let i = 0; i < 36; i++) {
          const tx = W * (0.48 + rnd() * 0.52);
          if (Math.abs(tx - W * 0.82) < 38) continue;
          const slope = tx < W * 0.84 ? 0.88 - ((tx - W * 0.48) / (W * 0.36)) * 0.26 : 0.62 + ((tx - W * 0.84) / (W * 0.16)) * 0.08;
          const ty = slope * H + rnd() * 12;
          drawPine(c, tx, ty + 20, 26 + rnd() * 44, 13 + rnd() * 16, '#081B2C');
        }

        // Silhuetas fortes de pinheiros no primeiro plano esquerdo
        const fgPines = [
          [0.03, 1.04, 0.92, 92], [0.09, 1.05, 0.72, 74], [0.16, 1.04, 1.02, 112],
          [0.24, 1.06, 0.64, 68], [0.95, 1.06, 0.84, 86], [0.99, 1.05, 0.96, 98]
        ];
        fgPines.forEach(([px, py, ph, pw]) => drawPine(c, px * W, py * H, ph * H, pw, '#05111D'));
}

export function paintWeather(heroCtx:CanvasRenderingContext2D,tw:number,th:number,now:number,
  mouseParallax:{x:number;y:number},animate:boolean) {
  // Fitas horizontais de neblina translúcida deslizando suavemente
  const t = animate ? now * 0.00018 : 0.4;
  for (let i = 0; i < 3; i++) {
    const mx = ((t * (28 + i * 16) + i * 260) % (tw + 420)) - 210;
    const my = th * (0.56 + i * 0.14);
    const mg = heroCtx.createRadialGradient(mx, my, 10, mx, my, 240);
    mg.addColorStop(0, 'rgba(182, 228, 248, 0.14)');
    mg.addColorStop(1, 'transparent');
    heroCtx.fillStyle = mg;
    heroCtx.fillRect(mx - 240, my - 56, 480, 112);
  }

  // Pequena cabana de madeira acesa na encosta direita (~82%, 65%)
  const cx = tw * 0.82 + mouseParallax.x * 1.1;
  const cy = th * 0.65 + mouseParallax.y * 1.1;
  const pulse = animate ? 0.92 + Math.sin(now * 0.0022) * 0.08 : 1;

  // Halo âmbar acolhedor iluminando a neblina e pinheiros vizinhos
  const halo = heroCtx.createRadialGradient(cx, cy - 6, 3, cx, cy - 4, 115 * pulse);
  halo.addColorStop(0, `rgba(255, 196, 108, ${0.62 * pulse})`);
  halo.addColorStop(0.32, `rgba(245, 152, 66, ${0.24 * pulse})`);
  halo.addColorStop(1, 'transparent');
  heroCtx.fillStyle = halo;
  heroCtx.fillRect(cx - 125, cy - 125, 250, 210);

  // Estrutura da cabana
  heroCtx.fillStyle = '#19120E';
  heroCtx.fillRect(cx - 22, cy - 14, 44, 18);
  heroCtx.beginPath();
  heroCtx.moveTo(cx - 28, cy - 13);
  heroCtx.lineTo(cx, cy - 27);
  heroCtx.lineTo(cx + 28, cy - 13);
  heroCtx.closePath();
  heroCtx.fill();
  // Janelas douradas
  heroCtx.fillStyle = `rgba(255, 214, 128, ${0.95 * pulse})`;
  heroCtx.fillRect(cx - 15, cy - 9, 9, 8);
  heroCtx.fillRect(cx - 3, cy - 9, 8, 8);
  heroCtx.fillRect(cx + 8, cy - 9, 8, 8);
  heroCtx.fillStyle = '#2B1B12';
  heroCtx.fillRect(cx - 11, cy - 9, 1.2, 8);
  heroCtx.fillRect(cx + 0.5, cy - 9, 1.2, 8);

}

export type SceneArt = "default" | "tent" | "forest" | "cabin"
export function paintScene(c:CanvasRenderingContext2D, W:number, H:number, variant:SceneArt) {
  const palettes = {
    default: { s0: '#071424', s1: '#123150', s2: '#2B6891', s3: '#88CDE9', m1: '#235174', m2: '#133552', fg: '#061320', mist: 'rgba(156,214,240,0.34)', glow: null },
    cabin:   { s0: '#090F1D', s1: '#162238', s2: '#273D5C', s3: '#4F7296', m1: '#1C2C46', m2: '#111D30', fg: '#070E18', mist: 'rgba(160,188,220,0.22)', glow: 'rgba(255,186,92,0.78)' },
    forest:  { s0: '#0A1921', s1: '#163844', s2: '#2A636E', s3: '#7BC0C6', m1: '#1F4E59', m2: '#12323B', fg: '#06151A', mist: 'rgba(176,226,228,0.36)', glow: null },
    tent:    { s0: '#08181A', s1: '#123A3B', s2: '#236661', s3: '#7EC9BE', m1: '#1A4F4B', m2: '#0F3331', fg: '#061716', mist: 'rgba(182,232,222,0.34)', glow: 'rgba(255,214,132,0.68)' }
  };
  const p = palettes[variant] || palettes.default;

  const sky = c.createLinearGradient(0, 0, W, H * 0.78);
  sky.addColorStop(0, p.s0); sky.addColorStop(0.38, p.s1); sky.addColorStop(0.74, p.s2); sky.addColorStop(1, p.s3);
  c.fillStyle = sky; c.fillRect(0, 0, W, H);

  const rad = c.createRadialGradient(W * 0.84, H * 0.14, 6, W * 0.82, H * 0.18, W * 0.42);
  rad.addColorStop(0, 'rgba(224,246,255,0.58)'); rad.addColorStop(1, 'transparent');
  c.fillStyle = rad; c.fillRect(0, 0, W, H);

  const mtn = (pts:number[][], col:string|CanvasGradient) => {
    c.fillStyle = col; c.beginPath(); c.moveTo(0, H);
    pts.forEach(([x, y]) => c.lineTo(x * W, y * H));
    c.lineTo(W, H); c.closePath(); c.fill();
  };
  mtn([[0,0.48],[0.18,0.22],[0.36,0.36],[0.52,0.16],[0.70,0.30],[0.86,0.12],[1,0.20]], p.m1);
  const mGrad = c.createLinearGradient(0, H * 0.08, 0, H);
  mGrad.addColorStop(0, p.m2); mGrad.addColorStop(1, p.fg);
  mtn([[0,0.36],[0.20,0.18],[0.42,0.38],[0.62,0.52],[0.80,0.32],[1,0.44]], mGrad);

  const mist = c.createLinearGradient(0, H * 0.34, 0, H * 0.88);
  mist.addColorStop(0, 'transparent'); mist.addColorStop(0.5, p.mist); mist.addColorStop(1, 'transparent');
  c.fillStyle = mist; c.fillRect(0, H * 0.3, W, H * 0.65);

  mtn([[0,0.52],[0.28,0.68],[0.56,0.82],[0.82,0.64],[1,0.56]], p.fg);
  const rnd = seeded(variant.length * 91 + 17);
  for (let i = 0; i < 34; i++) {
    const x = rnd() * W;
    const base = x < W * 0.55 ? 0.54 + (x / (W * 0.55)) * 0.32 : 0.86 - ((x - W * 0.55) / (W * 0.45)) * 0.28;
    drawPine(c, x, base * H + 18, H * (0.14 + rnd() * 0.22), W * (0.03 + rnd() * 0.035), p.fg);
  }
  drawPine(c, W * 0.04, H * 1.04, H * 0.78, W * 0.14, p.fg);
  drawPine(c, W * 0.12, H * 1.04, H * 0.58, W * 0.11, p.fg);
  drawPine(c, W * 0.96, H * 1.04, H * 0.68, W * 0.13, p.fg);

  if (p.glow) {
    const gx = W * (variant === 'cabin' ? 0.78 : 0.68), gy = H * 0.68;
    const gl = c.createRadialGradient(gx, gy, 2, gx, gy, W * 0.18);
    gl.addColorStop(0, p.glow); gl.addColorStop(1, 'transparent');
    c.fillStyle = gl; c.fillRect(0, 0, W, H);
    if (variant === 'tent') {
      c.fillStyle = 'rgba(255,222,150,0.92)';
      c.beginPath(); c.moveTo(gx, gy - H * 0.12); c.lineTo(gx + W * 0.055, gy + H * 0.02); c.lineTo(gx - W * 0.055, gy + H * 0.02); c.closePath(); c.fill();
    } else {
      c.fillStyle = '#18110D'; c.fillRect(gx - 18, gy - 11, 36, 14);
      c.fillStyle = 'rgba(255,214,126,0.95)'; c.fillRect(gx - 12, gy - 7, 8, 6); c.fillRect(gx + 3, gy - 7, 8, 6);
    }
  }
}


export function rainDrops(scene:boolean) {
  return Array.from({length:scene?72:85},(_,i)=>{
    const r=seeded(scene?400+i*29:900+i*31)
    return {x:r(),y:r(),len:10+r()*14,speed:scene?.5+r()*.55:.48+r()*.52}
  })
}
