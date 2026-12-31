// Original panoramic illustration, Hạ Long at sunrise.
function bay(){
let seed=39,rand=()=>((seed=seed*16807%2147483647)/2147483647),r=Math.round
const gradient=(id,a,b)=>`<linearGradient id="${id}" x2="0" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`
let scene=`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 324">
<defs>${gradient('sky','#88cccc','#fff1ca')}${gradient('sea','#83c4bc','#187d8c')}${gradient('mist','#5a9da9','#a0cec2')}${gradient('jade','#197484','#459f99')}${gradient('pine','#124960','#167879')}${gradient('rock','#0b2c45','#0c5058')}
<radialGradient id="light"><stop stop-color="#ffeabb" /><stop offset="1" stop-color="#ffedcc" stop-opacity="0"/></radialGradient>
<filter id="grain"><feTurbulence type="fractalNoise" baseFrequency=".54" numOctaves="3" stitchTiles="stitch"/></filter>
</defs><rect width="1000" height="210" fill="url(#sky)"/><ellipse cx="622" cy="115" rx="325" ry="185" fill="url(#light)"/>
<circle fill="#fff8d9" cx="622" cy="106" r="52"/>`
for(let i=0;i<42;i++)scene+=`<ellipse cx="${r(rand()*1040)}" cy="${r(50+rand()*123)}" rx="${r(12+rand()*126)}" ry="${1+rand()*2}" opacity=".21" fill="#fff6e0"/>`
function layer(y,fill,points,jag){
let d='M'+points[0].join(' '),prev=points[0]
for (const [x,h] of points.slice(1)){
let n=Math.ceil(Math.hypot(x-prev[0],h-prev[1])/2)
for(let i=1;i<=n;i++){
let t=i/n
d+='L'+r(prev[0]+(x-prev[0])*t+(rand()-.5)*jag)+' '+r(prev[1]+(h-prev[1])*t+(rand()-.5)*jag)
}
prev=[x,h]
}
d+='L'+prev[0]+' '+y+'H'+points[0][0]+'Z'
scene+=`<path fill="url(#${fill})" d="${d}"/><path fill="#004d63" opacity=".14" transform="translate(0 ${1.32*y})scale(1 -.32)" d="${d}"/>`
}
scene+='<rect y="184" width="1000" height="140" fill="url(#sea)"/>'
layer(185,'mist',[[0,115],[260,75],[297,140],[332,155],[352,144],[388,152],[400,117],[419,104],[430,107],[454,147],[475,152],[488,140],[499,144],[508,163],[526,167],[553,157],[571,162],[603,179],[628,166],[659,165],[690,129],[713,130],[730,94],[749,88],[780,129],[1000,70]],4)
layer(198,'jade',[[0,20],[196,46],[227,115],[252,136],[265,106],[286,98],[300,110],[316,156],[335,176],[356,163],[386,177],[411,184],[417,196]],6)
layer(201,'jade',[[678,201],[692,180],[739,165],[753,132],[785,119],[798,65],[814,56],[830,52],[857,93],[880,114],[925,56],[1000,60]],6)
layer(224,'pine',[[0,45],[48,67],[89,34],[136,28],[160,49],[172,91],[173,129],[188,151],[196,179],[219,173],[231,151],[253,161],[269,198],[310,213],[317,224]],7)
layer(242,'pine',[[751,241],[766,214],[802,205],[820,164],[841,151],[853,151],[871,127],[879,82],[904,57],[923,49],[932,26],[959,9],[1000,18]],7)
for(let i=0;i<390;i++){
let y=r(185+rand()*139),sun=i%4===0, x=sun?622+(rand()-.5)*(y-152)*1.3:rand()*1000
scene+=`<path d="M${r(x)} ${y}h${r(rand()*(sun?37:92))}" stroke="${sun?'#fff1ae':'#ceeee1'}" stroke-width="${rand()*2+.3}" opacity="${sun?.57:.24}"/>`
}
layer(279,'rock',[[-8,59],[21,71],[38,112],[52,142],[61,185],[110,212],[131,251],[169,263],[190,279]],9)
layer(323,'rock',[[841,323],[870,290],[925,257],[951,213],[969,163],[1010,130]],9)
function boat(x,y,s){
scene+=`<g transform="translate(${x} ${y})scale(${s})"><path d="M-68 0h149l-82 4z" fill="#e1f6db"/><path d="M-66 -14Q-17 -5 64 -15L46 -2H-45Z" fill="#192e3b"/><path d="M-35 -23h71l8 11h-85z" fill="#763528"/><path d="M-44 -21h88l-8 -5h-72z" fill="#272d34"/><path d="M-35 -17h70" stroke="#ffd791" stroke-width="4" stroke-dasharray="7 4"/>
${[[-14,1],[26,.68]].map(([a,b])=>`<g transform="translate(${a} -25)scale(${b})"><path stroke="#412b22" stroke-width="2" d="M0 0V-115"/><path fill="#d45b31" d="M0 -109 Q-44 -79 -36 -11L19 -15Q6 -51 0 -109"/><path fill="#ffac50" d="M0 -109L19 -15L1 -13Z"/>${[[-12,18],[-33,13],[-53,9],[-73,5],[-92,2]].map(([y,w],k)=>`<path d="M${[-36,-36,-33,-26,-16][k]} ${y}l${[54,49,42,31,18][k]} -4" stroke="#963f2a" stroke-width="1.5"/>`).join('')}</g>`).join('')}
<path fill="#783e2d" opacity=".38" d="M-53 4h104l-44 8 29 4 -51 2 33 9 -53 -5 18 -7 -27 -3 24 -3Z"/></g>`
}
boat(722,217,.28);boat(433,267,.94)
for(const [x,y,k] of [[300,43,.7],[342,58,1],[373,40,.55],[385,71,.5],[518,97,.53]])scene+=`<path transform="translate(${x} ${y}) scale(${k})" d="M-14 -6Q-3 -5 0 0Q5 -7 14 -6Q5 -4 0 4Q-4 -3 -14 -6" fill="#13495b"/>`
return scene+'<rect width="100%" height="100%" filter="url(#grain)" opacity=".105" style="mix-blend-mode:multiply"/></svg>'
}
module.exports=bay
