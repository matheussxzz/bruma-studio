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
      const cx=W*.82,cy=H*.65,pulse=1
        // Halo âmbar acolhedor iluminando a neblina e pinheiros vizinhos
        const halo = c.createRadialGradient(cx, cy - 6, 3, cx, cy - 4, 115 * pulse);
        halo.addColorStop(0, `rgba(255, 196, 108, ${0.62 * pulse})`);
        halo.addColorStop(0.32, `rgba(245, 152, 66, ${0.24 * pulse})`);
        halo.addColorStop(1, 'transparent');
        c.fillStyle = halo;
        c.fillRect(cx - 125, cy - 125, 250, 210);

        // Estrutura da cabana
        c.fillStyle = '#19120E';
        c.fillRect(cx - 22, cy - 14, 44, 18);
        c.beginPath();
        c.moveTo(cx - 28, cy - 13);
        c.lineTo(cx, cy - 27);
        c.lineTo(cx + 28, cy - 13);
        c.closePath();
        c.fill();
        // Janelas douradas
        c.fillStyle = `rgba(255, 214, 128, ${0.95 * pulse})`;
        c.fillRect(cx - 15, cy - 9, 9, 8);
        c.fillRect(cx - 3, cy - 9, 8, 8);
        c.fillRect(cx + 8, cy - 9, 8, 8);
        c.fillStyle = '#2B1B12';
        c.fillRect(cx - 11, cy - 9, 1.2, 8);
        c.fillRect(cx + 0.5, cy - 9, 1.2, 8);
}
