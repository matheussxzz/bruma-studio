export type DirectorFrame = {
  update(data: {
    stage:string; title:string; detail:string; start:number; pct:number; cancelling:boolean
    error:string; done:boolean; paused:boolean; canCancel:boolean
    footer:string; notice:string; log:string[]; reuse:string; distance:string; lufs:string
    rows:{label:string;summary:string;time:string}[]
    playing:boolean; busy:boolean; toggle:()=>void; redo:()=>void; hold:()=>void; open:()=>void
    back:()=>void; cancel:()=>void
  }):void
  dispose():void
}
export function mountDirector(frame:HTMLIFrameElement):DirectorFrame
