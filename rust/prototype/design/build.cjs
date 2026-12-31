const fs=require('fs'), {icons}=require('lucide'),read=p=>fs.readFileSync(p,'utf8')
const html=read('index.html'),js=read('ui.js')
let symbols=''
for(const id of new Set([...((html+js).matchAll(/@([A-Z]\w*)/g))].map(m=>m[1]))){
if(!icons[id])throw Error(id)
symbols+='<symbol id="'+id+'" viewBox="0 0 24 24">'+icons[id].map(([t,attr])=>'<'+t+' '+Object.entries(attr).map(([a,v])=>a+'="'+v+'"').join(' ')+'/>').join('')+'</symbol>'
}
const data='data:image/svg+xml;base64,'+Buffer.from(require('./art')()).toString('base64')
const out=html.replace('STYLES',()=>read('style.css')).replace('ASSETS',()=>symbols).replace('SCRIPT',()=>js).replace('BAY',data).replace(/@([A-Z]\w*)/g,'<svg class="icon" aria-hidden="true"><use href="#$1"/></svg>')
const license=read(require.resolve('lucide').split('/dist/')[0]+'/LICENSE')
fs.writeFileSync('../DT-Office.html',out+'\n<!-- Lucide icons\n'+license.replace(/--/g,'—')+'-->')
