const $=s=>document.querySelector(s), all=s=>[...document.querySelectorAll(s)],el=id=>document.getElementById(id),hide=(id,x)=>el(id).hidden=x
const state=[['Du lịch xanh.docx','pages','#356bea','@FileText'],['Ngân sách.xlsx','sheet','#169767','@Sheet'],['Đề án.pptx','slides','#ec7142','@Presentation']]
let closed=new Set(),active=0,outline=false,zoom=100,menu='main',focusState,selection,cur=0,onlySelection=false,timer,serial=0
const button=(act,icon,t)=>'<button data-do="'+act+'" title="'+(t||'')+'">'+icon+'</button>'
const root=()=>el(state[active][1]),pages=()=>[...root().children]
function note(t){el('toast').textContent=t;hide('toast',false);clearTimeout(timer);timer=setTimeout(()=>hide('toast',true),2300)}
const art=$('.paper img').src
el('slides').innerHTML=['Du lịch xanh Việt Nam','Bảo vệ vịnh Hạ Long','Cùng hành động'].map((title,n)=>'<div class="slide" contenteditable="true"><img src="'+art+'" style="object-position:'+ (45+22*n)+'% center"><div class="kicker">HẠ LONG · 2026</div><h1>'+title+'</h1><p>'+['Kế hoạch phát triển du lịch bền vững tại vịnh Hạ Long','Giảm nhựa dùng một lần trên mỗi chuyến tàu.','Lắp đặt hai trạm tiếp nước và theo dõi kết quả hằng tháng.'][n]+'</p></div>').join('')
const data=[['Hạng mục','Số lượng','Đơn giá (₫)','Tổng (₫)'],['Trạm tiếp nước',2,8000000,16000000],['Bình cá nhân',300,75000,22500000],['Bản đồ du lịch',1500,3000,4500000],['Tập huấn',4,2500000,10000000]]
el('sheet').innerHTML='<table><tr><th></th>'+[...'ABCDEFGH'].map(x=>'<th>'+x+'</th>').join('')+'</tr>'+Array.from({length:30},(_,i)=>'<tr><th>'+(i+1)+'</th>'+Array.from({length:8},(_,j)=>'<td contenteditable="true">'+(data[i]?.[j]??'')+'</td>').join('')+'</tr>').join('')+'</table>'
function tabs(){
el('files').innerHTML=state.map(([name,id,color,icon],i)=>closed.has(i)?'':'<div class="tab '+(i===active?'chosen':'')+'" data-do="tab'+i+'" tabindex="0"><span class="tile" style="background:'+color+'">'+icon+'</span><div>'+name+'</div>'+button('close'+i,'@X','Đóng tab')+'</div>').join('')
$('.tab.chosen').scrollIntoView({inline:'nearest',block:'nearest'})
}
function change(n){
hide('toast',true);closed.delete(n);active=n;cur=0;outline=false;selection=null;onlySelection=false
state.forEach((a,i)=>hide(a[1],i!==n));tabs();renderTools('main');refresh();renderChat();el('stage').scrollTo(0,0)
}
function thumbs(){
el('sidehead').innerHTML=active===1?'Bảng tính':button('pages',active===2?'Slide':'Trang')+button('outline','Đề mục')
const buttons=all('#sidehead button');buttons[+outline]?.classList.add('selected')
const side=el('thumbs');side.replaceChildren()
if(active===1){side.innerHTML=button('jump0','@Table2 Ngân sách');return}
pages().forEach((p,n)=>{
if(outline){for(const h of p.querySelectorAll('h1,h2')){const b=document.createElement('button');b.textContent=h.innerText;b.onclick=()=>h.scrollIntoView({block:'start'});side.append(b)}return}
const a=document.createElement('div');a.className='thumb'+(cur===n?' on':'');a.dataset.do='jump'+n;a.tabIndex=0
let m=document.createElement('div');m.className='mini';let copy=p.cloneNode(true);copy.contentEditable=false;copy.inert=true;copy.style.zoom='1'
let w=Math.min(137,(el('thumbs').clientWidth||185)*.66);m.style.width=w+'px';m.style.height=w*(active===2?.562:1.414)+'px';copy.style.transformOrigin='0 0';copy.style.transform='scale('+w/760+')';m.append(copy);a.append(m,String(n+1));side.append(a)
})
}
function scale(){
let stage=el('stage'),width=stage.clientWidth
root().style.zoom=(active===1?1:Math.min(1,(width-(width<700?20:74))/760))*zoom/100
el('zoom').value=zoom;el('percent').textContent=zoom+'%'
}
function refresh(){scale();thumbs();statusBar()}
function statusBar(){
el('position').textContent=active===1?'Trang tính 1':(active===2?'Slide ':'Trang ')+(cur+1)+' / '+pages().length
el('words').textContent=active===1?'Bảng mẫu':root().innerText.split(/\s+/).filter(Boolean).length+' từ'
}
el('stage').onscroll=()=>{
if(active===1)return
let threshold=el('stage').getBoundingClientRect().top+el('stage').clientHeight*.45
cur=Math.max(0,pages().findLastIndex(p=>p.getBoundingClientRect().top<threshold))
all('.thumb').forEach((t,i)=>t.classList.toggle('on',i===cur));statusBar()
}
const options=(key,labels)=>'<select aria-label="'+key+'" data-key="'+key+'">'+labels.map(x=>'<option>'+x+'</option>').join('')+'</select>'
function renderTools(which){
menu=which;all('nav button').forEach(b=>b.classList.toggle('chosen',b.dataset.do===menu))
let list={
main:[['bold','@Bold','In đậm'],['italic','@Italic','In nghiêng'],['underline','@Underline','Gạch chân'],['strikeThrough','@Strikethrough','Gạch ngang'],['foreColor','@Baseline','Màu chữ'],['hiliteColor','@Highlighter','Đánh dấu'],null,['justifyLeft','@AlignLeft','Căn trái'],['justifyCenter','@AlignCenter','Căn giữa'],['justifyRight','@AlignRight','Căn phải'],['justifyFull','@AlignJustify','Căn đều'],null,['insertUnorderedList','@List','Danh sách'],['insertOrderedList','@ListOrdered','Đánh số'],['outdent','@Outdent','Giảm thụt lề'],['indent','@Indent','Tăng thụt lề'],null,['removeFormat','@Eraser','Xóa định dạng']],
insert:[['picture','@Image Hình ảnh'],['table','@Table2 Bảng 3 × 3'],['insertHorizontalRule','@Minus Đường kẻ']],
layout:[['margin','@PanelLeft Lề trang'],['lines','@List Giãn dòng'],['justifyLeft','@AlignLeft Căn trái'],['justifyCenter','@AlignCenter Căn giữa'],['justifyRight','@AlignRight Căn phải']],
view:[['theme','@Moon Sáng / tối'],['focus','@Maximize Tập trung'],['sidebar','@PanelLeft Điều hướng'],['fit','@Scan Vừa trang'],['ai','@Sparkles Trợ lý DT']]
}
el('tools').innerHTML=(menu==='main'?options('style',['Văn bản thường','Tiêu đề 1','Tiêu đề 2'])+options('fontName',['Arial','Georgia','Courier New','Times New Roman'])+options('fontSize',[12,10,14,18,24,32])+'<s></s>':'')+list[menu].map(it=>it?button(...it):'<s></s>').join('')
}
let lastEdit
document.addEventListener('selectionchange',()=>{
let s=getSelection()
if(!s.rangeCount||!root().contains(s.anchorNode)||!root().contains(s.focusNode))return
selection=s.getRangeAt(0).cloneRange()
for(const b of all('#tools button'))b.classList.toggle('active',document.queryCommandState(b.dataset.do))
})
function edit(action,value){
if(!selection||!selection.startContainer.isConnected||!root().contains(selection.startContainer)){const t=root().querySelector('p,td')||root().firstElementChild;t.focus();selection=document.createRange();selection.selectNodeContents(t);selection.collapse(false)}
const s=getSelection();s.removeAllRanges();s.addRange(selection)
document.execCommand(action,false,value);statusBar()
}
el('tools').onchange=e=>{
let k=e.target.dataset.key,v=e.target.value
if(k==='style')edit('formatBlock',['p','h1','h2'][e.target.selectedIndex])
else if(k==='fontSize')edit(k,({10:2,12:3,14:4,18:5,24:6,32:7})[v])
else edit(k,v)
}
el('stage').oninput=()=>{el('save').innerHTML='@Pencil Bản nháp';statusBar();clearTimeout(lastEdit);lastEdit=setTimeout(thumbs,500)}
function download(){
let blob=new Blob(['<!doctype html><html lang="vi"><meta charset="utf-8"><title>'+state[active][0]+'</title><style>'+document.querySelector('style').textContent+'body{display:block;padding:30px;overflow:auto;height:auto} @media print{.paper,.slide{break-after:page;box-shadow:none}body{padding:0}}</style><body><div id="'+state[active][1]+'">'+root().innerHTML.replaceAll('contenteditable="true"','')+'</div></body></html>'],{type:'text/html;charset=utf-8'})
const a=document.createElement('a');a.href=URL.createObjectURL(blob);a.download=state[active][0].split('.')[0]+'.html';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),2000)
}
function message(question,text){
const chat=el('chat'),q=document.createElement('div'),a=document.createElement('div')
q.className='ask';q.textContent=question;a.className='answer'
a.innerHTML='<b><span class="spark">@Sparkles</span> DT AI</b><div class="result"></div><div class="actions">'+button('paste','@Plus Chèn vào tài liệu')+button('copy','@Copy','Sao chép')+button('repeat','@RefreshCw','Tạo lại')+'</div>'
let result=a.querySelector('.result')
if(Array.isArray(text)){
result.innerHTML='<p>Tài liệu có ba ý chính</p><ul></ul>'
for(const item of text){let li=document.createElement('li');li.textContent=item;result.lastChild.append(li)}
}else{let p=document.createElement('p');p.textContent=text;result.append(p)}
chat.append(q,a);chat.scrollTop=chat.scrollHeight
}
function renderChat(){
el('chat').replaceChildren();el('question').value='';$('#context span').textContent='Tài liệu hiện tại'
if(active===0)message('Tóm tắt tài liệu này', ['Bảo tồn hệ sinh thái biển vịnh Hạ Long khi phát triển du lịch.','Giảm rác thải nhựa bằng cách bố trí các trạm tiếp nước trên tuyến tàu.','Tạo thêm thu nhập cho người dân qua trải nghiệm tại làng chài.'])
else intro()
}
function intro(){el('chat').innerHTML='<div class="answer"><b><span class="spark">@Sparkles</span> DT AI</b><p>Thử trích ý từ nội dung đang mở.</p>'+button('summary','@List Tóm tắt nhanh')+'</div>'}
function respond(q){
const t=onlySelection?selection?.toString():root().innerText
let sentences=(t||'').split(/\n+|(?<=\.)\s+/).filter(x=>x.length>20)
const keys=q.toLowerCase().split(/\s+/).filter(x=>x.length>3)
let hits=sentences.filter(x=>keys.some(w=>x.toLowerCase().includes(w)))
message(q,((hits.length?hits:sentences).slice(0,3).join(' ')||t?.slice(0,280)||'Hãy chọn một đoạn văn để thử tóm tắt.'))
}
function send(){let q=el('question').value.trim();if(q)respond(q);el('question').value=''}
el('question').onkeydown=e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();send()}}
el('zoom').oninput=e=>{zoom=Number(e.target.value);scale()}
function popup(b,html){
const p=el('popup');p.innerHTML=html;hide('popup',false);const r=b.getBoundingClientRect();p.style.left=Math.min(r.left,innerWidth-p.offsetWidth-5)+'px';p.style.top=r.bottom+5+'px'
}
function focusMode(){
if(!focusState){focusState=[el('assistant').hidden,$('aside').hidden];hide('assistant',true);$('aside').hidden=true}
else{[el('assistant').hidden,$('aside').hidden]=focusState;focusState=null}
refresh()
}
document.addEventListener('mousedown',e=>{if(e.target.closest('button'))e.preventDefault()})
document.addEventListener('keydown',e=>{
if(e.key==='Escape'){hide('popup',true);if(focusState)focusMode()}
if(e.key==='Enter'&&e.target.matches('.tab,.thumb'))e.target.click()
if((e.ctrlKey||e.metaKey)&&e.key==='s'){e.preventDefault();download()}
})
document.addEventListener('click',async e=>{
const b=e.target.closest('[data-do]');hide('popup',true);if(!b)return
const k=b.dataset.do,n=Number(k.match(/\d+$/)?.[0]),result=b.closest('.answer')?.querySelector('.result')
if(k==='file')popup(b,button('add','@Plus Văn bản mới')+button('download','@Download Tải bản HTML')+[...closed].map(i=>button('tab'+i,'@File Mở lại '+state[i][0])).join(''))
else if(k==='add'){
let id='new'+(++serial),box=document.createElement('div');box.id=id;box.innerHTML='<article contenteditable="true" class="paper"><p><br></p></article>';el('stage').append(box);state.push(['Văn bản '+serial,id,state[0][2],state[0][3]]);change(state.length-1);box.firstChild.focus()
}
else if(k.startsWith('close')){if(state.length-closed.size===1)return note('Cần giữ một tài liệu đang mở');closed.add(n);if(n===active)change(state.findIndex((_,i)=>!closed.has(i)));else tabs()}
else if(/^tab\d/.test(k))change(n)
else if(k.startsWith('jump')){pages()[n].scrollIntoView({block:'start'});if(innerWidth<=1090)$('aside').hidden=true}
else if(k==='pages'||k==='outline'){outline=k==='outline';thumbs()}
else if(k==='theme'){el('theme').innerHTML=document.body.classList.toggle('dark')?'@Sun':'@Moon'}
else if(k==='sidebar'){$('aside').hidden=!$('aside').hidden;refresh()}
else if(k==='focus')focusMode()
else if(k==='collapse')document.body.classList.toggle('fold')
else if(k==='ai'){hide('assistant',!el('assistant').hidden);scale()}
else if(['main','layout','view','insert'].includes(k))renderTools(k)
else if(k==='download')download()
else if(k==='send')send()
else if(k==='clear')intro()
else if(k==='summary')respond('Tóm tắt nhanh')
else if(k==='context'){onlySelection=!onlySelection;$('#context span').textContent=onlySelection?'Vùng chọn':'Tài liệu hiện tại'}
else if(k==='copy'){try{await navigator.clipboard.writeText(result.innerText);note('Đã sao chép')}catch{const r=document.createRange();r.selectNodeContents(result);getSelection().removeAllRanges();getSelection().addRange(r);note('Nhấn Ctrl+C để sao chép')}}
else if(k==='paste'){edit('insertText','\n'+result.innerText);note('Đã chèn vào tài liệu')}
else if(k==='repeat')respond(b.closest('.answer').previousElementSibling.textContent)
else if(['plus','minus','reset','fit'].includes(k)){zoom=Math.max(50,Math.min(160,k==='plus'?zoom+10:k==='minus'?zoom-10:100));scale()}
else if(k==='lines'||k==='margin'){
if(active===1)return note('Tùy chọn này áp dụng cho trang văn bản')
pages().forEach(p=>{if(k==='lines')p.style.lineHeight=p.style.lineHeight?'':'2';else p.style.paddingInline=p.style.paddingInline?'':'38px'});thumbs()
}
else if(k==='picture'){
const f=document.createElement('input');f.type='file';f.accept='image/png,image/jpeg,image/webp';f.onchange=()=>{if(!f.files[0])return;const r=new FileReader();r.onload=()=>edit('insertImage',r.result);r.readAsDataURL(f.files[0])};f.click()
}
else if(k==='table')edit('insertHTML','<table>'+('<tr>'+'<td> </td>'.repeat(3)+'</tr>').repeat(3)+'</table>')
else if(k==='foreColor'||k==='hiliteColor')popup(b,(k==='foreColor'?['#143147','#3262ee','#0f9081','#c24150']:['#fff089','#9de2cc','#ccddff','#ffcccc']).map(c=>button(k+c,'<span style="width:50px;height:18px;background:'+c+'"></span>',c)).join(''))
else if(k.includes('#'))edit(k.split('#')[0],'#'+k.split('#')[1])
else edit(k)
})
window.addEventListener('resize',refresh)
$('aside').hidden=innerWidth<=1090;hide('assistant',innerWidth<=920);change(0)
const rows=el('sheet').querySelector('table').rows
const money=new Intl.NumberFormat('vi-VN')
function calculate(){
let sum=0
for(let i=2;i<=5;i++){
let cells=rows[i].cells
let value=[2,3].map(j=>Number(cells[j].innerText.replace(/[.\s]/g,'').replace(',','.'))).reduce((x,y)=>x*y)
sum+=value
cells[4].contentEditable=false
cells[4].textContent=Number.isFinite(value)?money.format(value):'Lỗi số'
}
rows[6].cells[1].textContent='Tổng ngân sách'
rows[6].cells[1].contentEditable=false
rows[6].cells[4].contentEditable=false
rows[6].cells[4].textContent=Number.isFinite(sum)?money.format(sum):'Lỗi số'
}
for(let i=2;i<=5;i++)rows[i].cells[3].textContent=money.format(data[i-1][2])
calculate()
el('sheet').addEventListener('input',calculate)
el('stage').addEventListener('paste',e=>{e.preventDefault();document.execCommand('insertText',false,e.clipboardData.getData('text/plain'))})
el('stage').addEventListener('drop',e=>e.preventDefault())
