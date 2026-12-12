export const P = {
  menu: ["M4 7h16", "M4 12h16", "M4 17h16"], zoom: ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6", "M10 7v6"],
  move: ["M5 12h14", "M8 9l-3 3 3 3", "M16 9l3 3-3 3"], chev: ["M6 9l6 6 6-6"], arrow: ["M4 12h14", "M13 7l5 5-5 5"],
  "au-loop": ["M4 9h13l-3-3", "M20 15H7l3 3"], "au-fx": ["M5 19c4 0 3-14 7-14", "M8 11h6", "M14 14l5 5", "M19 14l-5 5"],
  "au-send": ["M4 12h10", "M11 8l4 4-4 4", "M18 5v14"], "au-eq": ["M5 20V10", "M12 20V4", "M19 20v-7", "M3 10h4", "M10 8h4", "M17 13h4"],
  "au-a": ["M5 5v14", "M5 12h14", "M15 8l4 4-4 4"], "au-b": ["M12 4v16", "M4 9l4 3-4 3", "M20 9l-4 3 4 3"],
  "au-snap": ["M7 4v7a5 5 0 0010 0V4", "M7 8h3", "M14 8h3"], "au-mark": ["M7 3h10v12l-5 5-5-5z"],
  "au-stop": ["M6 6h12v12H6z"], "au-play": ["M7 5l11 7-11 7z"], "au-pause": ["M8 5v14", "M16 5v14"], "au-start": ["M6 5v14", "M18 5l-9 7 9 7z"],
  "au-rew": ["M11 18l-7-6 7-6v12z", "M20 18l-7-6 7-6v12z"], "au-ff": ["M13 6l7 6-7 6V6z", "M4 6l7 6-7 6V6z"], "au-end": ["M18 5v14", "M6 5l9 7-9 7z"],
  "au-rec": ["M12 18a6 6 0 100-12 6 6 0 000 12z"], "au-loop2": ["M5 10V8h12l-3-3", "M19 14v2H7l3 3"], "au-skip": ["M4 12h3", "M17 12h3", "M8 8l4 4-4 4", "M16 8l-4 4 4 4"],
  "z-in": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6", "M10 7v6"], "z-out": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 10h6"],
  "z-fit": ["M10 17a7 7 0 100-14 7 7 0 000 14z", "M20 20l-5-5", "M7 8v4h6V8"],
};

export const TRACKS = [
  ["#2fb889", "#183c33"],
  ["#b17ff0", "#33244a"],
  ["#e5c400", "#4a3f05"],
  ["#2ec4cc", "#12393c"],
  ["#e266f0", "#43204a"],
  ["#97dd3f", "#2e3f14"],
  ["#9cc8ff", "#13427e"],
];

// Versão conectada ao motor. Usa picos do clipe, sem gerar amostras aleatórias.
export function drawStereo(g,x0,y,w,h,color,channels,peak) {
 const half=h/channels
 for(let ch=0;ch<channels;ch++){
   const c=y+half*ch+half/2
   g.fillStyle=color
   for(let x=Math.ceil(x0);x<x0+w;x++){
     const a=Math.max(.4,Math.min(1,peak(ch,x))*(half/2-1))
     g.fillRect(x,c-a,1,a*2)
   }
   if(ch){g.fillStyle='#ffffff33';g.fillRect(x0,Math.floor(y+half*ch),w,1)}
 }
}
