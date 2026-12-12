const palette=['#30D158','#BF5AF2','#FFB92D','#5AC8FA','#FF528C','#8CE959','#0A84FF','#FF9863','#8A8AFF','#54E4CC']
export function trackAccent(index:number){return palette[Math.max(0,index)%palette.length]}
