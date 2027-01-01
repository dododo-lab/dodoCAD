'use strict';
const $=id=>document.getElementById(id), canvas=document.querySelector('canvas'), c=canvas.getContext('2d');
const icons={
 연장:'M20 3V21M3 12H9M12 12H17M14 9L17 12L14 15',
 모따기:'M4 21V12L12 4H21M4 8V4H8',
 속성:'M5 4H19V20H5ZM9 9H15M9 13H15M9 17H12',
PDF:'M5 3H14L19 8V21H5ZM14 3V8H19M12 10V17M9 14L12 17L15 14',
문자:'M4 7V4h16v3M12 4v16M8 20h8',배율:'M3 12V3h18v18h-9M3 14h7v7H3ZM12 12l5-5m-5 0h5v5',대칭:'M12 2v20M8 5L2 19h6ZM16 5l6 14h-6Z',
세로:'M6 2H18V22H6Z M11 19h2',가로:'M2 6H22V18H2Z M19 11v2',태블릿:'M2 4H22V20H2Z M10 17h4',
메뉴:'M3 6h18M3 12h18M3 18h18',undo:'M9 5L3 11l6 6M3 11h11q7 0 7 9',redo:'M15 5l6 6-6 6M21 11H10q-7 0-7 9',
스냅:'M4 4v10a8 8 0 0 0 16 0V4h-5v10a3 3 0 0 1-6 0V4ZM4 8h5m6 0h5',
레이어:'M2 7l10-5 10 5-10 5ZM2 12l10 5 10-5M2 17l10 5 10-5',
맞춤:'M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6M8 8h8v8H8Z',
격자:'M4 4h16v16H4ZM4 12h16M12 4v16',입력:'M2 5h20v14H2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M7 14h10',
선:'M6 18L18 6M2 17h5v5H2ZM17 2h5v5h-5Z',원:'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 12l6-6',
사각형:'M3 5h18v14H3Z',호:'M3 20Q3 3 21 3M3 16v5h5M16 3h5v5',
폴리선:'M3 19L8 5l8 12 5-14M6 3h4v4H6ZM14 15h4v4h-4Z',
선택:'M5 3l15 10-8 1-4 7Z',이동:'M2 12h20M12 2v20M9 5l3-3 3 3M5 9l-3 3 3 3M19 9l3 3-3 3M9 19l3 3 3-3',
복사:'M8 8h13v13H8ZM4 16H3V3h13v1',회전:'M4 9a9 9 0 1 1 1 9M4 3v6h6',
옵셋:'M2 2h20v20H2ZM7 7h10v10H7Z',자르기:'M3 4l18 16M3 20L21 4M15 3v18',모깎기:'M4 21V13Q4 4 13 4H21',삭제:'M3 6h18M6 6l1 15h10l1-15M10 3h4M10 10v7m4-7v7',
거리:'M3 5v14M21 5v14M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4',각도:'M21 20H3L17 3M13 20q0-6-4-7',
반경:'M20 16A9 9 0 1 1 18 5M12 12L21 3M15 3h6v6',면적:'M3 4h18v16H3ZM3 12l8-8M3 20L19 4M11 20l10-10',
돌출:'M3 7l9-5 9 5v10l-9 5-9-5ZM3 7l9 5 9-5M12 12v10',
오빗:'M22 12a10 5 0 1 1-20 0 10 5 0 1 1 20 0M12 2a5 10 0 1 1 0 20 5 10 0 1 1 0-20',
보기:'M2 12Q12-3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
잠금:'M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3',닫기:'M6 6l12 12M6 18L18 6',
Draw:'M3 21l1-6L17 2l5 5L9 20ZM14 5l5 5',Edit:'M4 4h16v16H4ZM9 4v16M4 9h16',
Measure:'M2 16L16 2l6 6L8 22ZM7 11l3 3M11 7l3 3M15 3l3 3'
};
icons.접기='M9 5l7 7-7 7';
icons['3D']=icons.돌출;
function button(host,name,action,active=false,label='',icon=name){
 const b=document.createElement('button');
 b.title=name;b.setAttribute('aria-label',name);b.classList.toggle('active',active);b.setAttribute('aria-pressed',active);
 b.innerHTML=(icons[icon]?'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round" stroke-linecap="round"><path d="'+icons[icon]+'"/></svg>':'')+label;
 b.onclick=action;host.append(b);return b;
}
icons.settings='M3 6H8M12 6H21M3 18H12M16 18H21M8 4H12V8H8ZM12 16H16V20H12ZM3 12H5M9 12H21M5 10H9V14H5Z';
icons.open='M2 19V5H9L11 7H20V10M2 19L5 10H22L19 19Z';
const pdfLabels={
 pdfScope:{all:'전체 도면',region:'선택 영역 지정',selection:'선택한 객체'},
 pdfOrientation:{auto:'자동',landscape:'가로 (A4)',portrait:'세로 (A4)'},
 pdfColorMode:{color:'컬러 (백지 보정)',monochrome:'흑백 (단색)'}
};
function pdfSummary(v,range=pdfLabels.pdfScope[v.pdfScope]){
 return [range,'A4 '+pdfLabels.pdfOrientation[v.pdfOrientation].split(' ')[0],
  v.pdfShowFrame?'도면틀 포함':'도면틀 제외',pdfLabels.pdfColorMode[v.pdfColorMode]].join(' · ')
}
let areaMode=null;
const defaults={showGrid:true,pdfScope:'all',pdfOrientation:'auto',pdfShowFrame:true,pdfColorMode:'color',gridStepMm:10,textHeightMm:5,extrusionHeightMm:18,coordinateDecimals:2,
 snaps:['끝점','중간점','중심','교차점','수직','사분점'],haptics:true,penOnly:false,launchMotion:true,autosaveEnabled:true};
const storageKey='dodoCAD.settings.v5';
let prefs=structuredClone(defaults);
const allowedNumbers={gridStepMm:[1,5,10,25,50],textHeightMm:[3.5,5,7,10],extrusionHeightMm:[5,10,18,25,50],coordinateDecimals:[0,1,2]};
const snapNames=[...defaults.snaps,'그리드','직교','극좌표'];
try{
 const stored=JSON.parse(localStorage.getItem(storageKey))||{};
 for(const key of Object.keys(defaults)){
  const value=stored[key];
  if((pdfLabels[key]&&typeof value==="string"&&Object.hasOwn(pdfLabels[key],value))||allowedNumbers[key]?.includes(value)||typeof defaults[key]==='boolean'&&typeof value==='boolean')prefs[key]=value;
 }
 if(Array.isArray(stored.snaps)&&stored.snaps.every(x=>snapNames.includes(x))){
  prefs.snaps=snapNames.filter(x=>stored.snaps.includes(x)&&!(x==='극좌표'&&stored.snaps.includes('직교')));
 }
}catch{}
const tabs={Draw:['선택','선','폴리선','원','호','사각형','문자'],Edit:['이동','복사','회전','배율','대칭','옵셋','자르기','연장','모깎기','모따기','삭제'],Measure:['거리','각도','반경','면적'],'3D':['돌출','오빗','맞춤']};
const palette=['#DCEAFA','#71CEFF','#F1B971','#50E4CF','#ACBBD0','#C19AFF','#EB96CF','#FFF28C'];
let layers=['외곽','볼트 홀','중심선','치수'].map((name,id)=>({id,name,color:id===2?'#F6AF63':palette[id],show:true,lock:false,lineType:id===2?'center':'continuous',extrudable:id<2}));
let items=layers.map(l=>({layer:l.id,m:[1,0,0,1,0,0]})),active=0,nextId=4;
let allSelected=false,firstEdge=null,distanceMm=5,radiusMm=5,previousLength='70';
const chosen=i=>allSelected?layer(i).show&&!layer(i).lock:selected===i;
const selection=()=>items.map((_,i)=>i).filter(chosen);
let stepMm=prefs.gridStepMm,base=null,ghost=null,drag=null;
const holes=[[-60,-25],[60,-25],[60,25],[-60,25]], corners=[[-68,-45],[68,-45],[80,-33],[80,33],[68,45],[-68,45],[-80,33],[-80,-33]];
const snaps=[], add=(x,y,type,i=0)=>snaps.push({x,y,type,i});
corners.forEach(([x,y],i)=>{const [a,b]=corners[(i+1)%8];add(x,y,'Endpoint');add((x+a)/2,(y+b)/2,'Midpoint')});
for(const [x,y] of holes){
 add(x,y,'Center',1);
 for(const r of [7,11])for(const [a,b] of [[1,0],[0,1],[-1,0],[0,-1]])add(x+r*a,y+r*b,'Quadrant',1);
}
for(const d of [-1,1]){add(24*d,0,'Center');add(35*d,0,'Quadrant');for(const k of [-11,11])add(24*d,k,'Endpoint')}
add(0,0,'Intersection',2);
const colors={Endpoint:'#63ed99',Midpoint:'#48ddff',Center:'#ffab58',Quadrant:'#c19aff',Intersection:'#ffe16b',Grid:'#99baff'};
const snapLabel={Endpoint:'끝점',Midpoint:'중간점',Center:'중심',Quadrant:'사분점',Intersection:'교차',Grid:'그리드',Perpendicular:'수직',Ortho:'직교',Polar:'극좌표'};
const enabled=new Set(Object.keys(colors).slice(0,-1));
let W,H,s,ox,oy,zoom=1,dx=0,dy=0,yaw=.55,pitch=.82,h=18,tab='Draw',tool='선',grid=prefs.showGrid,point=null,snap=null,selected=-1,popup='',field=0;
const values=['70','0','0,0','@0,0'], fields=['길이','각도','x,y','@dx,dy'],past=[],future=[];
const is3=()=>tab==='3D', narrow=()=>W<620;
const frame=$('frame');
let camera2D=null;
let expanded=false,tablet=false,penOnly=prefs.penOnly,inspector='',lastPanel='레이어',heightDraft='18.00';
function layout(){
 const w=frame.clientWidth,windowHeight=frame.clientHeight;
 tablet=frame.classList.contains('tablet')&&w>=600&&windowHeight>=480;
 expanded=tablet&&w>=840&&windowHeight>=520;
 frame.classList.toggle('expanded',expanded);
 frame.classList.toggle('medium',tablet&&!expanded);
 frame.classList.toggle('compact',frame.classList.contains('tablet')&&windowHeight<480);
 if(!expanded&&popup)inspector='';
 const range=$('height').querySelector('input');
 range.max=tablet?Math.max(100,h):Math.max(65,h);
 range.step=tablet?'0.01':'1';
 $('height').querySelector('span').textContent=tablet?'높이':'돌출';
 $('height').querySelector('output').value=(tablet?h.toFixed(2):h)+' mm';
 ui()
}
function setHeight(value){
 h=value;heightDraft=h.toFixed(2);
 $('height').querySelector('input').value=h;
 $('height').querySelector('output').value=(tablet?heightDraft:h)+' mm';
 if(inspector==='입력')sheet();
 paint()
}
const views={등각:[.55,.82],평면:[0,85*Math.PI/180],정면:[0,Math.PI/36],측면:[Math.PI/2,Math.PI/36]};
let preset='등각',example=null;
function fit(){zoom=1;dx=dy=0;point=snap=null;paint()}
function choose(t,k=tabs[t][0]){
 example=null;
 firstEdge=null;
 if(isCorner()||isCorner(k))point=snap=null;
 if(isCorner()&&!isCorner(k))values[0]=previousLength;
 if(isCorner(k)){
  if(!isCorner())previousLength=values[0];
  field=0;fresh=true;values[0]=String(k==='모따기'?distanceMm:radiusMm)
 }
 if(allSelected||isCorner(k)||k==='연장'){allSelected=false;selected=-1}
 if(!expanded||t==='3D'&&inspector==='속성')inspector='';
 const returning=is3()&&t!=='3D'&&camera2D;
 if(is3()!==(t==='3D')){
  fresh=true;point=snap=null;
  if(returning)({zoom,dx,dy,selected}=camera2D);
  else{camera2D={zoom,dx,dy,selected};zoom=1;dx=dy=0}
 }
 base=ghost=drag=null;tab=t;tool=k;popup='';if(t!=='Edit'&&!returning)selected=-1;
 if(k==='맞춤')fit(); ui();
 if(isCorner())canvas.focus({preventScroll:true});
}
function ui(){
 const top=$('top');top.replaceChildren();
 button(top,'메뉴',()=>panel('파일'));
 top.insertAdjacentHTML('beforeend','<span id="title">Bracket_01.dxf</span><div id="modes"></div>');
 for(const m of ['2D','3D'])button($('modes'),m,()=>choose(m==='2D'?'Draw':'3D'),is3()===(m==='3D'),m,'');
 for(const [id,a,b] of [['undo',past,future],['redo',future,past]]){
 const el=button(top,id,()=>historyStep(a,b));el.id=id;el.disabled=!a.length}
 if(tablet)button(top,'펜 전용',()=>{penOnly=!penOnly;prefs.penOnly=penOnly;persistPrefs();ui();$('pen').focus()},penOnly,'펜 전용','Draw').id='pen';
 button(top,'스냅',()=>panel('스냅'),popup==='스냅'||grid).title='격자 표시 · 그리드 간격'+(is3()?'':' · 스냅');
 if(tablet){
 const toggle=button(top,'인스펙터',()=>panel(inspector?'':lastPanel),!!inspector,'','레이어');
 toggle.setAttribute('aria-expanded',!!inspector)
 }else button(top,'레이어',()=>panel('레이어'),inspector==='레이어');
 const rail=$('rail');rail.replaceChildren();
 button(rail,'맞춤',fit);if(!is3())button(rail,'격자',toggleGrid,grid);
 if(!is3())button(rail,'입력',commandInput,inspector==='입력');
 if(!expanded&&!is3()){
  const b=button(rail,'속성',()=>panel('속성'),inspector==='속성');
  if(selection().length)b.setAttribute('aria-label','속성, '+selection().length+'개 선택');
  b.classList.toggle('marked',selection().length>0)
 }
 $('tabs').replaceChildren();$('tools').replaceChildren();
 for(const [t,label] of Object.entries({Draw:'그리기',Edit:'편집',Measure:'측정','3D':'3D'}))button($('tabs'),label,()=>choose(t),tab===t,label,t);
 for(const k of tabs[tab])button($('tools'),k,()=>choose(tab,k),tool===k,k);
 $('tools').querySelector('[aria-label="모따기"]')?.setAttribute('aria-keyshortcuts','K');
 $('view').classList.toggle('cornerMode',isCorner());
 $('cornerKeys').textContent=isCorner()?'방향키로 외곽 변 이동, Enter로 선택, Esc로 취소':'';
 const current=$('tools').querySelector('.active');
 if(expanded&&current){const list=$('tools');list.scrollTop=current.offsetTop-list.offsetTop-(list.clientHeight-current.offsetHeight)/2}
 else if(current)$('tools').scrollLeft=current.offsetLeft-current.parentNode.offsetLeft-($('tools').clientWidth-current.offsetWidth)/2;
 $('views').hidden=$('solidInfo').hidden=!is3();
 $('views').replaceChildren();
 if(is3())for(const [name,angles] of Object.entries(views)){
  const b=button($('views'),name,()=>{
   [yaw,pitch]=angles;preset=name;fit();markView()
  },preset===name,name,'');
  b.dataset.view=name
 }
 $('coords').hidden=is3();$('height').hidden=!is3();
 $('help').textContent=is3()?'드래그로 오빗 회전 · 휠로 확대 · 슬라이더로 높이 조절':'드래그로 이동 · 휠로 확대 · 좌표를 눌러 치수 입력';
 if(!isCorner()&&instructions())$('help').textContent=tool==='배율'?'기준점 지정 후 좌표를 눌러 배율 입력 · 다른 위치에서 드래그해 조절':'캔버스에서 '+instructions()+' · Esc로 취소';
 if(isCorner())$('help').textContent='브래킷 외곽의 이웃한 두 변 · 방향키로 이동 · Enter로 선택 · 좌표를 눌러 수치 입력 · Esc로 취소';
 if(areaMode)$('help').textContent='두 손가락 또는 마우스 오른쪽 버튼으로 이동 · 핀치나 휠로 확대 · Esc로 취소';
 sheet();paint()
}
let fresh=false;
function panel(p){
 if(p==='레이어'||p==='입력'||p==='속성'){
  popup='';lastPanel=p;inspector=inspector===p?'':p;fresh=p==='입력'
 }else if(p||popup){
  popup=popup===p?'':p;if(!expanded)inspector=''
 }else inspector='';
 ui()
}
const snapshot=()=>JSON.stringify({layers,items,active,example,selected,allSelected});
function save(){past.push(snapshot());future.length=0}
function resetEdit(){example=null;allSelected=false;firstEdge=null;base=ghost=drag=null;point=snap=null;selected=-1}
function historyStep(a,b){
 if(!a.length)return;
 b.push(snapshot());
 resetEdit();({layers,items,active,example,selected,allSelected}=JSON.parse(a.pop()));if(example&&!is3())inspector="속성";ui()
}
function toggle(l,key){save();l[key]=!l[key];resetEdit();ui()}
const dialog=$('editor');
let formOrigin;
function form(title,detail,html,submit,action='확인'){
 formOrigin=document.activeElement.getAttribute('aria-label');
 $('heading').textContent=title;$('detail').textContent=detail;
 $('inputs').innerHTML=html;$('error').textContent='';
 $('apply').textContent=action;$('apply').classList.toggle('danger',action==='삭제');
 $('entry').onsubmit=e=>{
  e.preventDefault();
  const error=submit();
  if(error){$('error').textContent=error;return}
  dialog.close();resetEdit();ui()
 };
 dialog.showModal();
 ($('inputs').querySelector('textarea,input')||$('cancel')).focus()
}
$('cancel').onclick=()=>dialog.close();
dialog.onclose=()=>{
 if(tool==='문자')point=snap=null;
 const origin=[...document.querySelectorAll('aside button')].find(b=>formOrigin&&b.getAttribute('aria-label')===formOrigin)??(inspector?$(expanded?'dock':'panel').querySelector('button'):$('tools').querySelector('.active'));
 origin?.focus({preventScroll:true});paint()
};
function addLayer(current=null){
 let color=current?.color||palette[0];
 form(current?'레이어 편집':'레이어 추가',current?'레이어 속성을 한 번에 적용합니다.':'추가한 레이어가 활성화됩니다.',
 '<label>레이어 이름<input id="layerName" autocomplete="off"></label>색상<div class="palette" role="group" aria-label="레이어 색상"></div>',()=>{
  const name=$('layerName').value.trim();
  if(!name||[...name].length>255||/[\x00-\x1f\x7f]/.test(name))return '이름은 제어 문자 없이 1~255자로 입력하세요.';
  if(layers.some(l=>l!==current&&l.name.toLowerCase()===name.toLowerCase()))return '중복되지 않는 이름을 입력하세요.';
  if(current){
   const next={name,color,lineType:$('lineType').value,extrudable:$('extrudable').checked};
   if(Object.keys(next).some(k=>current[k]!==next[k])){save();Object.assign(current,next)}
  }else{save();active=nextId++;layers.push({id:active,name,color,show:true,lock:false,lineType:'continuous',extrudable:true})}
 },current?'적용':'추가');
 if(current){
  $('layerName').value=current.name;
  $('inputs').insertAdjacentHTML('beforeend','<label>선종<select id="lineType"><option value="continuous">실선</option><option value="center">중심선</option><option value="hidden">숨은선</option></select></label><label class="switch"><input type="checkbox" id="extrudable">3D 돌출 단면에 포함</label>');
  $('lineType').value=current.lineType;$('extrudable').checked=current.extrudable
 }
 const host=dialog.querySelector('.palette');
 for(const hex of new Set([...palette,color])){
  const b=button(host,hex,()=>{
   color=hex;
   for(const el of host.children){
    const on=el===b;el.classList.toggle('active',on);el.setAttribute('aria-pressed',on);el.textContent=on?'✓':''
   }
  },hex===color,hex===color?'✓':'');
  const colorName=['외곽','볼트 홀','중심선','치수','숨은선','보조선','해치','주석'][palette.indexOf(hex)]||'현재 색상';
  b.setAttribute('aria-label',colorName+' '+hex);b.type='button';b.style.setProperty('--swatch',hex)
 }
}
function removeLayer(l){
 const target=layers.find(t=>t.id===active&&t!==l)||layers.find(t=>t!==l);
 if(!target)return;
 form('레이어 삭제',l.name+'의 객체를 '+target.name+' 레이어로 옮깁니다. 실행 취소할 수 있습니다.','',()=>{
  save();for(const item of items)if(item.layer===l.id)item.layer=target.id;
  active=target.id;layers.splice(layers.indexOf(l),1)
 },'삭제')
}
function writeText([x,y]){
 const l=layers.find(l=>l.id===active);
 form('문자 입력',l.name+' · ('+x.toFixed(prefs.coordinateDecimals)+', '+y.toFixed(prefs.coordinateDecimals)+') mm',
 '<label>내용<textarea id="content" rows="3" placeholder="여러 줄 입력 가능"></textarea></label><div class="pair"><label>글자 높이 (mm)<input id="size" type="number" step="any" value="'+prefs.textHeightMm+'"></label><label>회전 각도 (°)<input id="angle" type="number" step="any" value="0"></label></div>',()=>{
  const content=$('content').value,size=$('size').valueAsNumber,angle=$('angle').valueAsNumber;
  if(!l.show||l.lock)return '보이고 잠기지 않은 레이어를 선택하세요.';
  if(!content.trim()||!(size>0)||!Number.isFinite(angle))return '내용, 양수 높이와 회전 각도를 확인하세요.';
  save();items.push({layer:active,content,size,angle,x,y,m:[1,0,0,1,0,0]})
 },'배치')
}
function sheet(){
 renderSheet($('dock'),expanded?inspector:'');
 renderSheet($('panel'),popup||(!expanded&&inspector))
}
function renderSheet(p,popup){
 p.replaceChildren();p.hidden=!popup;if(!popup)return;
 function row(text){const d=document.createElement('div');d.append(document.createElement('span'));d.firstChild.textContent=text;p.append(d);return d}
 if(tablet&&p===$(expanded?'dock':'panel')&&inspector){
 const head=row('');head.replaceChildren();head.className='inspector';
 for(const [id,label] of [['레이어','레이어'],['속성','속성'],['입력','키패드']]){
  const b=button(head,label,()=>{
   if(inspector!==id){panel(id);document.querySelector('.inspector .active')?.focus()}
  },id===inspector,label,'');
  if(id==='속성'){
   b.disabled=is3();
   if(selection().length){b.classList.add('marked');b.setAttribute('aria-label','속성, '+selection().length+'개 선택')}
  }
 }
 button(head,'접기',()=>{inspector='';ui()})
 }else button(row(popup==='입력'?'치수 미리보기':popup),'닫기',()=>panel(''));
 if(popup==='속성')renderProperties(p);
 if(popup==='레이어'){
 button(p,'레이어 추가',()=>addLayer(),false,'＋ 레이어 추가').className='add';
 const counts=new Map();
 for(const t of items)counts.set(t.layer,(counts.get(t.layer)||0)+1);
 for(const l of layers){
 const d=row('');d.className='layer';d.replaceChildren();
 const dot=document.createElement('i');dot.style.background=l.color;d.append(dot);
 const name=button(d,l.name,()=>{active=l.id;ui()},active===l.id,'','');
 name.classList.add('name');name.textContent=(l.id===active?'✓ ':'')+l.name;
 const count=counts.get(l.id)||0;
 const meta=document.createElement('small');meta.textContent=count+'개'+({center:' · 중심선',hidden:' · 숨은선'}[l.lineType]||'');
 name.append(meta);name.setAttribute('aria-label',l.name+' '+meta.textContent);
 button(d,l.name+' 보기',()=>toggle(l,'show'),l.show,'','보기');
 button(d,l.name+' 잠금',()=>toggle(l,'lock'),l.lock,'','잠금');
 icons.pencil='M4 16L16 4L20 8L8 20L3 21ZM13 7L17 11';
 button(d,l.name+' 레이어 편집',()=>addLayer(l),false,'','pencil');
 const del=button(d,l.name+' 삭제',()=>removeLayer(l),false,'','삭제');
 del.className='remove';del.disabled=layers.length===1;if(del.disabled)del.setAttribute('aria-label','마지막 레이어는 삭제할 수 없습니다')
 }}
 if(popup==='스냅'){
 const sw=button(row('격자 표시'),'격자 표시',toggleGrid,grid,grid?'켜짐':'꺼짐');
 sw.removeAttribute('aria-pressed');sw.setAttribute('role','switch');sw.setAttribute('aria-checked',grid);
 row('그리드 간격 (mm)');
 const chips=row('');chips.replaceChildren();chips.className='chips';
 for(const n of [1,5,10,25,50])button(chips,n+' mm',()=>{stepMm=n;point=snap=null;ui()},stepMm===n,String(n))
 }
 if(popup==='스냅'&&!is3())for(const type in colors){
 const d=row(snapLabel[type]);d.firstChild.style.color=colors[type];
 button(d,snapLabel[type],()=>{enabled.has(type)?enabled.delete(type):enabled.add(type);snap=null;ui()},enabled.has(type),enabled.has(type)?'켜짐':'꺼짐')}
 if(popup==='파일'){
 row('Bracket_01.dxf · mm · 읽기 전용 샘플');

 for(const name of ['열기','DWG / DXF 가져오기'])button(p,name,()=>$('drawing').click(),false,name,'open');
 button(p,'앱 설정',openPrefs,false,'앱 설정','settings');
 for(const [name,scope] of [['PDF로 내보내기',prefs.pdfScope],['선택 영역 PDF 내보내기','region']]){
  button(p,name,()=>startPdf(scope),false,name,'PDF').removeAttribute('aria-pressed')
 }
 button(p,'초기화',fit,false,'화면 맞춤','맞춤');
 for(const [a,b,name] of [[past,future,'undo'],[future,past,'redo']])button(p,name,()=>historyStep(a,b),false,name).disabled=!a.length}
 if(popup==='입력'){
 if(is3())row('돌출 높이 (mm)');else if(isCorner())row(tool==='모따기'?'거리 (mm)':'반지름 (mm)');else{const d=row('');for(let i=0;i<4;i++)button(d,fields[i],()=>{field=i;fresh=true;sheet()},field===i,fields[i],'');
 }
 const v=row('');v.className='value';v.firstChild.textContent=(is3()?heightDraft:values[field])||'—';
 const keys=row('');keys.id='keys';keys.replaceChildren();
 for(const key of '7 8 9 ⌫ 4 5 6 Tab 1 2 3 − 0 . , Enter'.split(' '))button(keys,key,()=>input(key),false,key).disabled=(is3()||isCorner())&&['Tab','−',','].includes(key);
 }
}
function input(k){
 if(is3()){
  if(k==='Enter'){
   const n=Number(heightDraft);
   if(!(n>=1&&n<=100)){document.querySelector('.value span').textContent='1~100 mm 입력';return}
   setHeight(n);fresh=true;return
  }
  if(k==='⌫')heightDraft=heightDraft.slice(0,-1);
  else if(/^[0-9.]$/.test(k)){
   const next=(fresh?'':heightDraft)+k;
   if(/^\d{0,3}(\.\d{0,2})?$/.test(next))heightDraft=next
  }else return;
  fresh=false;sheet();return
 }
 let v=values[field];
 if(k==='Tab'){field=(field+1)%4;fresh=true;}
 else if(k==='Enter'){
 if(isCorner()&&(!v||!Number.isFinite(+v)||+v<0||(tool==='모깎기'&&+v===0))){
  notifyPdf(!v||!Number.isFinite(+v)?'숫자를 입력하세요':tool==='모깎기'?'반지름은 0보다 커야 합니다':'모따기 거리는 0 이상이어야 합니다');
  fresh=true;return
 }
 const parts=v.replace(/^@/,'').split(',');
 if(parts.length!==(field<2?1:2)||parts.some(x=>!x||!Number.isFinite(+x))||(!field&&(tool==='모따기'?+v<0:+v<=0))){document.querySelector('.value span').textContent='입력값 확인';return}
 if(isCorner()){
  if(tool==='모따기')distanceMm=+v;else radiusMm=+v;
  $('notice').hidden=true;panel('');canvas.focus();return
 }
 panel('');return
 }else{
 if(fresh&&k!=='⌫')v=field===3?'@':'';
 fresh=false;
 if(k==='⌫')v=v.slice(0,-1);
 else if(v.length<19)v+=k==='−'?'-':k;
 values[field]=field===3&&!v?'@':v}
 if(!isCorner()&&instructions())$('help').textContent=tool==='배율'?'기준점 지정 후 좌표를 눌러 배율 입력 · 다른 위치에서 드래그해 조절':'캔버스에서 '+instructions()+' · Esc로 취소';
 sheet();paint()
}
document.onkeydown=e=>{
 const modal=document.querySelector('dialog[open]');
 if(e.key==='Escape'&&e.repeat){e.preventDefault();return}
 // 대화상자의 기본 Esc, 입력 편집, 배열 탭 이동만 허용한다.
 if(modal&&!e.target.matches('#arrayDialog nav button'))return;
 if(!launch.hidden){if(e.key==="Escape")finishLaunch();return}
 if(e.target.matches('.inspector button:not(:last-child),#arrayDialog nav button')&&['ArrowRight','ArrowLeft'].includes(e.key)){
  e.preventDefault();
  const group=e.target.parentElement;
  const buttons=[...group.querySelectorAll('button:enabled')].filter(b=>!b.matches('.inspector button:last-child'));
  buttons[(buttons.indexOf(e.target)+(e.key==='ArrowRight'?1:-1)+buttons.length)%buttons.length].focus();
  return
 }
 if(modal||e.isComposing||e.target.matches('input,textarea,select'))return;
 if(areaMode){if(e.key==='Escape')finishArea(false);return}
 if(!is3()&&!popup&&!e.altKey&&!e.shiftKey){
  const key=e.key.toLowerCase(),cmd=e.ctrlKey||e.metaKey;
  if(cmd&&key==='a'){e.preventDefault();if(!e.repeat)selectAll();return}
  if(!cmd&&['j','x'].includes(key)){
   e.preventDefault();if(e.repeat)return;
   if(inspector!=='속성'&&(example||selected===0&&!allSelected))panel('속성');
   document.querySelector('[aria-keyshortcuts="'+key.toUpperCase()+'"]')?.click();return
  }
  if(!cmd&&['e','k'].includes(key)){if(!e.repeat)choose('Edit',key==='e'?'연장':'모따기');return}
 }
 if(e.ctrlKey&&e.key===','&&!e.altKey&&!e.shiftKey){e.preventDefault();if(!e.repeat)openPrefs();return}
 if(isCorner()&&!popup&&(inspector!=='입력'||(expanded&&e.target===canvas))){
  if(e.key==='Escape'&&firstEdge!==null){e.preventDefault();firstEdge=point=null;paint();return}
  if(e.target===canvas&&['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Enter',' '].includes(e.key)){
   e.preventDefault();
   if(e.key.startsWith('Arrow'))stepEdge(['ArrowLeft','ArrowUp'].includes(e.key)?-1:1);
   else if(!e.repeat)pickEdge();
   return
  }
 }
 if(isCorner()&&e.key==='Tab')return;
 if(isCorner()&&e.key==='Escape'&&expanded&&!popup&&inspector!=='입력'){choose('Draw','선택');return}
 if(e.key==='Escape'){if(popup||inspector)panel('');else choose('Draw','선택')}
 else if(!popup&&inspector==='입력'&&!e.target.closest('.inspector')&&/^(Backspace|Tab|Enter|[0-9.,-])$/.test(e.key)){e.preventDefault();input(e.key==='Backspace'?'⌫':e.key)}
};
$('coords').onclick=commandInput;
document.querySelector('input').oninput=e=>setHeight(+e.target.value);
for(const [i,id] of ['portrait','landscape','tablet'].entries()){
 const name=['세로','가로','태블릿'][i];
 button($('devices'),name,e=>{
 $('frame').className=id;for(const b of $('devices').children){b.classList.toggle('active',b===e.currentTarget);b.setAttribute('aria-pressed',b===e.currentTarget)}
 popup='';inspector='';fit();layout();if(expanded&&!areaMode)panel('레이어')},i===2,name)
}
// 월드 좌표는 mm, 화면 좌표는 CSS px
const tau=2*Math.PI,screen=(x,y)=>[ox+x*s,oy-y*s];
function line(a,b,color,width=1,dash=[]){
 c.beginPath();c.moveTo(...a);c.lineTo(...b);c.strokeStyle=color;c.lineWidth=width;c.setLineDash(dash);c.stroke();c.setLineDash([])
}
function text(str,x,y,color,size=12){
 c.font='500 '+size+'px ui-monospace,monospace';c.textAlign='center';c.textBaseline='middle';c.fillStyle=color;c.fillText(str,x,y)
}
function grid2(){
 const step=stepMm*s;
 for(let i=Math.floor(-ox/step);i<=(W-ox)/step;i++){
 const x=ox+i*step;line([x,0],[x,H],!i?'#356856':i%10?'#192330':'#273644')}
 for(let i=Math.floor(-oy/step);i<=(H-oy)/step;i++){
 const y=oy+i*step;line([0,y],[W,y],!i?'#713e47':i%10?'#192330':'#273644')}
}
const outer=new Path2D(),slot=new Path2D(),bore=new Path2D(),ring=new Path2D();
corners.forEach(p=>outer.lineTo(...p));outer.closePath();
slot.arc(24,0,11,-Math.PI/2,Math.PI/2);slot.arc(-24,0,11,Math.PI/2,Math.PI*1.5);slot.closePath();
for(const [x,y] of holes)for(const [p,r] of [[bore,7],[ring,11]]){p.moveTo(x+r,y);p.arc(x,y,r,0,tau);p.closePath()}
function compound(...paths){const p=new Path2D();for(const path of paths)p.addPath(path);return p}
function color(i){return layer(i).lock?'#718399':chosen(i)?'#fff28c':layer(i).color}
function dim(a,b,offset,label){
 const col=color(3),[x,y]=screen(...a),[u,v]=screen(...b),len=Math.hypot(u-x,v-y);
 c.save();c.translate(x,y);c.rotate(Math.atan2(v-y,u-x));
 for(const [t,d] of [[0,1],[len,-1]]){
 line([t,Math.sign(offset)*4],[t,offset+Math.sign(offset)*6],col);
 c.beginPath();c.moveTo(t,offset);c.lineTo(t+d*9,offset-3);c.lineTo(t+d*9,offset+3);c.fillStyle=col;c.fill()}
 line([0,offset],[len,offset],col);
 const w=label.length*8+10;c.fillStyle='#0f141b';c.fillRect((len-w)/2,offset-10,w,20);text(label,len/2,offset,col,13);c.restore()
}
function dashFor(i){
 return {center:[12,4,2,4],hidden:[6,4]}[layer(i).lineType]||[]
}
function sample(group,m){
 c.save();c.translate(ox,oy);c.scale(s,-s);
 if(group===0){
  c.save();c.clip(outer);
  const face=compound(outer,slot);
  if(layer(1).show)face.addPath(bore,m.inverse().multiply(matrix(1)));
  c.fillStyle='#27486266';c.fill(face,'evenodd');c.restore()
 }
 for(const [p,i,w] of [[outer,0,2],[slot,0,2],[ring,1,1.4],[bore,1,2]]){
 if(i!==group)continue;
 c.setLineDash(dashFor(i).map(n=>n/s));c.strokeStyle=color(i);c.lineWidth=(chosen(i)?3:w)/s;c.stroke(p)}
 c.restore();
 if(group===2){
 const center=(a,b)=>line(screen(...a),screen(...b),color(2),1,dashFor(2));
 center([-90,0],[90,0]);center([0,-52],[0,52]);
 for(const [x,y] of holes){center([x-15,y],[x+15,y]);center([x,y-15],[x,y+15])}}
 if(group===3){
 dim([-80,33],[80,33],-12*s-27,'160.00');
 dim([-68,-45],[-68,45],-12*s-24,'90.00');
 dim([-60,-25],[60,-25],20*s+25,'120.00');
 const a=screen(60,32),b=screen(narrow()?65:72,narrow()?39:47),d=[b[0]+14,b[1]];
 line(a,b,color(3));line(b,d,color(3));text('4×Ø14',d[0]+22,d[1],color(3))}
}
const editing=()=>tool==='배율'||tool==='대칭';
const layer=i=>layers.find(l=>l.id===items[i].layer);
const world=([x,y])=>[(x-ox)/s,(oy-y)/s];
const mapPoint=(m,x,y)=>[m.a*x+m.c*y+m.e,m.b*x+m.d*y+m.f];
const matrix=i=>new DOMMatrix(items[i].m);
function scaleBy(f){
 const [x,y]=base;
 return new DOMMatrix().translate(x,y).scale(f).translate(-x,-y)
}
function reflect([u,v]){
 const [x,y]=base;
 if(Math.hypot(u-x,v-y)<1e-8)return null;
 const a=Math.atan2(v-y,u-x)*180/Math.PI;
 return new DOMMatrix().translate(x,y).rotate(2*a).scale(1,-1).translate(-x,-y)
}
function commit(m){
 const {a,b,c,d,e,f}=m.multiply(matrix(selected));
 if(![a,b,c,d,e,f].every(Number.isFinite))return false;
 save();items[selected].m=[a,b,c,d,e,f];return true
}
function scaleForm(){
 form('배율 입력','기준점은 고정됩니다. 드래그하려면 취소하세요.',
 '<label>배율 (×)<input type="number" step="any" value="1.5" id="factor"></label>',()=>{
  const f=$('factor').valueAsNumber;
  if(!(f>0)||!commit(scaleBy(f)))return '0보다 큰 유한한 배율을 입력하세요.'
 })
}
function commandInput(){if(tool==='배율'&&base)scaleForm();else panel('입력')}
function isCorner(k=tool){return k==='모따기'||k==='모깎기'}
// 화면상 실제 외곽에서 가장 가까운 변을 찾는다. 짧은 사선은 끝점 스냅으로 덮지 않는다.
function outlinePoints(){
 const m=matrix(0);
 return corners.map(p=>screen(...mapPoint(m,...p)))
}
function edgeAt(v){
 if(!point||!layer(0).show||layer(0).lock)return null;
 let best=24,index=null;
 v.forEach(([x,y],i)=>{
  const [u,w]=v[(i+1)%v.length],a=u-x,b=w-y;
  const t=Math.max(0,Math.min(1,((point[0]-x)*a+(point[1]-y)*b)/(a*a+b*b)));
  const d=Math.hypot(point[0]-x-t*a,point[1]-y-t*b);
  if(d<best){best=d;index=i}
 });
 return index
}
function stepEdge(dir){
 const v=outlinePoints(),n=v.length,i=((edgeAt(v)??firstEdge??-dir)+dir+n)%n;
 point=v[i].map((x,j)=>(x+v[(i+1)%n][j])/2);
 $('selectionStatus').textContent='외곽 '+(i+1)+'번 변'+(firstEdge===null?'':cornerShape(v,i).error||', 적용 가능');
 paint()
}
function cornerShape(v,i){
 const n=v.length,j=(firstEdge+1)%n===i?i:firstEdge;
 if(i===null||!((firstEdge+1)%n===i||(i+1)%n===firstEdge))return {error:'이웃한 두 직선 변을 선택하세요'};
 const p=v[j],a=v[(j+n-1)%n],b=v[(j+1)%n];
 const len=q=>Math.hypot(q[0]-p[0],q[1]-p[1]);
 const unit=q=>q.map((x,k)=>(x-p[k])/len(q)),u=unit(a),w=unit(b);
 const half=Math.acos(u[0]*w[0]+u[1]*w[1])/2;
 if(!(half>1e-6&&half<Math.PI/2-1e-6))return {error:'평행한 변은 연결할 수 없습니다'};
 const r=tool==='모깎기'?radiusMm*s:0,t=r?r/Math.tan(half):distanceMm*s;
 if(t+1e-7*s>=Math.min(len(a),len(b)))return {error:r?'반지름을 줄이세요':'선 길이보다 짧은 거리를 입력하세요'};
 const cut=d=>p.map((x,k)=>x+t*d[k]);
 return {p,start:cut(u),end:cut(w),r,t}
}
function pickEdge(){
 const v=outlinePoints(),i=edgeAt(v);
 if(i===null){paint();notifyPdf('잠기지 않은 브래킷 외곽 변을 선택하세요');return}
 $('notice').hidden=true;
 if(firstEdge===null)firstEdge=i;
 else{
  const {error}=cornerShape(v,i);
  if(error){paint();notifyPdf(error);return}
  firstEdge=point=null;
  notifyPdf(tool+' 미리보기 완료 · 원본 유지')
 }
 paint()
}
function drawCorner(){
 const v=outlinePoints(),i=edgeAt(v),mint='#50e4cf',sky='#71ceff';
 const edge=(j,col)=>line(v[j],v[(j+1)%v.length],col,3);
 if(firstEdge===null){if(i!==null)edge(i,sky);return}
 edge(firstEdge,mint);
 const [mx,my]=v[firstEdge].map((x,k)=>(x+v[(firstEdge+1)%v.length][k])/2);
 c.fillStyle=mint;c.fillRect(mx-4,my-4,8,8);
 const {p,start,end,r,t,error}=cornerShape(v,i);
 if(error)return;
 const trace=([x,y],scale)=>{
  const project=q=>[x+(q[0]-p[0])*scale,y+(q[1]-p[1])*scale];
  const a=project(start),b=project(end);
  c.beginPath();c.moveTo(...a);
  if(r)c.arcTo(x,y,...b,r*scale);else c.lineTo(...b);
  c.strokeStyle='#09151f';c.lineWidth=6;c.stroke();
  c.strokeStyle=mint;c.lineWidth=3;c.stroke();
  for(const q of [a,b]){c.fillStyle=sky;c.fillRect(q[0]-3,q[1]-3,6,6)}
 };
 trace(p,1);
 if(t>0&&H>310&&W>280){
  // 확대창은 후보 반대편에 두고 실제 절단점 사이의 선 또는 원호만 강조한다.
  const x=p[0]<W/2?W*.64:W*.36,y=H/2;
  c.save();c.beginPath();c.arc(x,y,48,0,tau);c.fillStyle='#0f1c28';c.fill();
  c.strokeStyle='#42637a';c.lineWidth=1;c.stroke();
  for(const q of [start,end])line([x,y],q.map((z,k)=>[x,y][k]+(z-p[k])*42/t),'#91aabe',1.5,[4,3]);
  trace([x,y],32/t);c.restore()
 }
}
function instructions(){
 if(tool==='연장')return '연장할 선·호·열린 폴리선 끝쪽을 탭하세요';
 if(isCorner())return firstEdge===null?tool+'할 첫 직선이나 폴리선 변을 선택하세요':
  '이웃한 변이나 둘째 직선을 선택하세요 ('+(tool==='모따기'?'거리: '+distanceMm:'반지름: '+radiusMm)+' mm)';
 if(tool==='문자')return '삽입 위치 지정';
 if(!editing())return '';
 if(selected<0)return '객체 선택';
 if(tool==='대칭')return !base?'축 첫 점 지정':ghost?'축 둘째 점 확정':'다른 축 점 지정';
 return !base?'기준점 지정':drag?'× '+drag.factor.toFixed(3):'좌표 탭 또는 드래그'
}
function labelBox(item){
 const lines=item.content.split('\n');
 c.font='500 '+item.size+'px system-ui';
 return [lines,Math.max(...lines.map(l=>c.measureText(l).width)),item.size*1.3]
}
function hit(p){
 if(snap?.i!=null)return snap.i;
 for(let i=items.length-1;i>=0;i--){
  if(!layer(i).show||layer(i).lock)continue;
  const m=matrix(i),[x,y]=mapPoint(m.inverse(),...p),r=9/s/Math.hypot(m.a,m.b);
  if(i>=4){
   const t=items[i],a=t.angle*Math.PI/180,u=x-t.x,v=y-t.y;
   const X=u*Math.cos(a)+v*Math.sin(a),Y=u*Math.sin(a)-v*Math.cos(a);
   const [lines,w,h]=labelBox(t);
   if(X>=-r&&X<=w+r&&Y>=-t.size-r&&Y<=(lines.length-1)*h+r)return i
  }else if(i===1&&holes.some(([a,b])=>Math.hypot(x-a,y-b)<=11+r))return i;
  else if(i===0){c.save();c.resetTransform();const inside=c.isPointInPath(outer,x,y);c.restore();if(inside)return i}
 }
 return -1
}
function renderItem(i,m,preview=false){
 if(!layer(i).show)return;
 c.save();
 c.translate(ox,oy);c.scale(s,-s);c.transform(m.a,m.b,m.c,m.d,m.e,m.f);
 if(preview)c.globalAlpha=.58;
 if(i<4){
  c.scale(1/s,-1/s);c.translate(-ox,-oy);sample(i,m)
 }else{
  const t=items[i];c.translate(t.x,t.y);c.rotate(t.angle*Math.PI/180);c.scale(1,-1);
  const [lines,w,h]=labelBox(t);
  c.fillStyle=color(i);c.textAlign='left';c.textBaseline='alphabetic';
  lines.forEach((l,j)=>c.fillText(l,0,j*h));
  if(chosen(i)){c.strokeStyle=color(i);c.lineWidth=1/s;c.strokeRect(0,-t.size,w,h*lines.length)}
 }
 c.restore()
}
function drawing(){
 if(grid)grid2();
 items.forEach((_,i)=>renderItem(i,matrix(i)));
 if(base){
  const a=screen(...base);
  if(ghost){
   renderItem(selected,ghost.multiply(matrix(selected)),true);
   if(tool==='대칭'&&point)line(a,point,'#71ceff',2,[6,4])
  }
  c.fillStyle='#50e4cf';c.fillRect(a[0]-4,a[1]-4,8,8)
 }
 if(isCorner()){drawCorner();return}
 if(point){
 if(tool==='연장'){
  const [x,y]=point,dir=x<W/2?1:-1;
  line([x,y],[x+dir*60,y],'#50e4cf',2,[6,4]);
  line([x+dir*60,y-12],[x+dir*60,y+12],'#71ceff',2)
 }
 const [x,y]=point,col=snap?colors[snap.type]:'#e7f2ff';
 line([x-21,y],[x+21,y],col);line([x,y-21],[x,y+21],col);
 c.strokeStyle=col;c.lineWidth=2;c.beginPath();
 switch(snap?.type){
 case 'Center':c.arc(x,y,8,0,tau);break;
 case 'Midpoint':c.moveTo(x,y-9);c.lineTo(x+9,y+7);c.lineTo(x-9,y+7);c.closePath();break;
 case 'Quadrant':c.moveTo(x,y-10);c.lineTo(x+10,y);c.lineTo(x,y+10);c.lineTo(x-10,y);c.closePath();break;
 case 'Intersection':c.moveTo(x-7,y-7);c.lineTo(x+7,y+7);c.moveTo(x+7,y-7);c.lineTo(x-7,y+7);break;
 default:c.rect(x-6,y-6,12,12)}
 c.stroke();
 if(snap){const tx=Math.max(49,Math.min(W-49,x)),ty=y<42?y+34:y-34;
 c.fillStyle='#0b131d';c.fillRect(tx-48,ty-11,96,22);text(snapLabel[snap.type],tx,ty,col)}
 }
}
function toggleGrid(){
 prefs.showGrid=grid=!grid;persistPrefs();ui();
 document.querySelector('[aria-label="'+(popup==='스냅'?'격자 표시':'격자')+'"]')?.focus()
}
function markView(){
 for(const b of $('views').children){
  const on=b.dataset.view===preset;b.classList.toggle('active',on);b.setAttribute('aria-pressed',on)
 }
}
function included(i){return layer(i).show&&layer(i).extrudable&&!items[i].construction}
let solidKey='',solidValid=false;
function solidInfo(){
 const key=[...items[0].m,...items[1].m,h,included(0),included(1)].join(',');
 if(key===solidKey)return solidValid;
 solidKey=key;
 // 브래킷 예제의 원호는 원당 64변인 다각형으로 근사한다.
 const m=matrix(0),n=matrix(1),det=t=>Math.abs(t.a*t.d-t.b*t.c);
 const area=(160*90-4*72-48*22-121*32*Math.sin(tau/64))*det(m)
  -(included(1)?4*49*32*Math.sin(tau/64)*det(n):0);
 const box=boundsOf([0]),vol=area*h;
 const unit=vol>=1000?' cm³':' mm³',v=vol>=1000?vol/1000:vol;
 const fmt=x=>Number(x.toFixed(2)).toLocaleString('ko-KR');
 const info=$('solidInfo');
 const html=!included(0)||area<=0?'돌출할 단면이 없습니다':
  '<b>'+[box.width,box.height,h].map(fmt).join(' × ')+' mm</b><span>체적 '+fmt(v)+unit+' · 삼각형 '+(included(1)?1336:296)+'개</span>';
 if(info.innerHTML!==html)info.innerHTML=html;
 solidValid=included(0)&&area>0;return solidValid
}
function model(){
 const valid=solidInfo();
 const a=Math.cos(yaw)*s,b=Math.sin(yaw)*s,q=Math.sin(pitch),z=Math.cos(pitch)*s;
 const transformed=(path,i)=>{const p=new Path2D();p.addPath(path,matrix(i));return p};
 const outline=transformed(outer,0),channel=transformed(slot,0),holes3=transformed(bore,1);
 const face=compound(outline,channel,...(included(1)?[holes3]:[]));
 c.save();c.translate(ox,oy+h*z/2);
 if(grid){
 const p=(x,y)=>[a*x-b*y,(-b*x-a*y)*q];
 for(let i=-400;i<=400;i+=stepMm){
 line(p(i,-400),p(i,400),i?'#1c2a37':'#376552');line(p(-400,i),p(400,i),i?'#1c2a37':'#734449')}}
 if(!valid){c.restore();return}
 c.save();c.transform(a,-b*q,-b,-a*q,0,0);
 if(layer(0).show){
 // 동일 단면의 수직 투영을 쌓아 관통부 안쪽까지 표시한다.
 const gradient=c.createLinearGradient(-80,0,80,0);
 gradient.addColorStop(0,'#45657f');gradient.addColorStop(.5,'#214361');gradient.addColorStop(1,'#538aae');
 c.fillStyle=gradient;
 const count=Math.ceil(h*z);
 for(let i=0;i<count;i++){
 c.fill(face,'evenodd');
 c.translate(b*z*h/(count*q*s*s),a*z*h/(count*q*s*s))}
 const top=c.createLinearGradient(-80,45,80,-45);top.addColorStop(0,'#c2e4fa');top.addColorStop(1,'#6191b7');c.fillStyle=layer(0).lock?'#687482':top;c.fill(face,'evenodd');
 c.strokeStyle=color(0);c.lineWidth=1.4/s;c.stroke(outline);c.stroke(channel)
 }else c.translate(b*z*h/(q*s*s),a*z*h/(q*s*s));
 if(included(1)){c.strokeStyle=layer(1).lock?'#667381':'#163a57';c.lineWidth=1.5/s;c.stroke(holes3);c.stroke(transformed(ring,1))}
 c.restore();c.restore()
}
function fitScale(){
 if(is3()){
  const box=boundsOf([0]),u=Math.abs(Math.cos(yaw)),v=Math.abs(Math.sin(yaw));
  const w=box.width*u+box.height*v,d=(box.width*v+box.height*u)*Math.sin(pitch)+h*Math.cos(pitch);
  return Math.max(.1,Math.min((W-48)/w,(H-(H<350&&W>=510?138:204))/d)*.9)
 }
 const small=H<340&&!narrow();
 return Math.max(.1,Math.min((W-(narrow()?78:150))/190,(H-(small?87:142))/(is3()?175:105)))
}
function paint(){
 if(!W)return;
 const small=H<340&&!narrow();
 s=zoom*fitScale();
 s=Math.max(.1,s);ox=W/2+dx-(narrow()&&!expanded?7:0);oy=H/2+dy-(small?0:12);
 c.clearRect(0,0,W,H);
 if(is3()){
  $('view').classList.toggle('short3',H<350);
  oy=H/2+dy-(H<350&&W>=510?0:30);ox=W/2+dx;model()
 }else drawing();
 if(areaMode){drawArea();return}
 const [x,y]=point||[ox,oy];
 if(!is3()){
  const digits=prefs.coordinateDecimals;
  $('hudX').textContent=((x-ox)/s).toFixed(digits);
  $('hudY').textContent=((oy-y)/s).toFixed(digits);
  $('hudSnap').hidden=!snap;
  if(snap){
   $('hudSnap').style.setProperty('--dot',colors[snap.type]);
   $('hudSnap').textContent=snapLabel[snap.type]
  }
  const n=example?(example.type==='parts'?(example.closed?4:3):1):allSelected?selection().length:Number(selected>=0),count=n?n+'개 선택':'';
  if($('hudCount').textContent!==count){
   $('hudCount').hidden=!count;
   $('hudCount').textContent=count;
   $('selectionStatus').textContent=count||'선택 해제'
  }
  $('hudFactor').hidden=!drag;
  if(drag)$('hudFactor').textContent='× '+drag.factor.toFixed(3);
  $('hudScale').textContent=W<=550?s.toFixed(1)+' px/mm':'1 mm = '+s.toFixed(1)+' px';
  $('coords').title=tool==='배율'&&base?'배율 입력':'치수 입력'
 }
 const prompt=instructions();
 const detail=drag?' · 배율 조절 중':prompt?' · '+prompt:is3()?' 드래그로 회전':' '+fields[field]+' '+values[field]+[' mm','°',' mm',' mm'][field];
 if($('hint').textContent!==tool+detail){
  const label=document.createElement('b');label.textContent=tool;
  $('hint').replaceChildren(label,detail)
 }
 if(!expanded&&W>490&&!small&&!is3()){const x=37,y=H-34;line([x,y],[x+28,y],'#ff737c',2);line([x,y],[x,y-28],'#60d599',2);text('X',x+38,y,'#ff737c');text('Y',x,y-38,'#60d599')}
}
function aim(x,y,pen=false){
 if(is3())return;
 const rawY=y;
 y+=pen?0:y<56?48:-48;
 point=[x,y];snap=null;let best=15;
 if(isCorner()){point=[x,rawY];paint();return}
 const candidates=snaps.map(p=>{const [x,y]=mapPoint(matrix(p.i),p.x,p.y);return {...p,x,y}});
 if(enabled.has('Grid'))candidates.push({x:Math.round((x-ox)/s/stepMm)*stepMm,y:Math.round((oy-y)/s/stepMm)*stepMm,type:'Grid'});
 for(const p of candidates){
 const l=p.i==null?null:layer(p.i);if(!enabled.has(p.type)||(l&&(l.lock||!l.show)))continue;
 const a=screen(p.x,p.y),d=Math.hypot(x-a[0],y-a[1]);
 if(d<best&&!(snap&&p.type==='Grid')){best=d;point=a;snap=p}}
 if(base&&tool==='대칭')ghost=reflect(world(point));
 if(drag){
  drag.factor=Math.hypot(x-drag.x,rawY-drag.y)/drag.radius;
  ghost=drag.factor>0?scaleBy(drag.factor):null
 }
 paint()
}
const pointers=new Map();
const pos=e=>{const r=canvas.getBoundingClientRect();return [e.clientX-r.left,e.clientY-r.top]};
function pinch(){const [[x,y],[u,v]]=pointers.values();return [(x+u)/2,(y+v)/2,Math.hypot(x-u,y-v)]}
function scaleAt(x,y,f){
 const next=Math.max(.35,Math.min(6,zoom*f)),k=next/zoom;
 dx+=(x-ox)*(1-k);dy+=(y-oy)*(1-k);zoom=next;point=snap=null;paint()
}
canvas.onwheel=e=>{
 e.preventDefault();
 const unit=e.deltaMode===1?16:e.deltaMode===2?H:1;
 scaleAt(...pos(e),Math.exp(-e.deltaY*unit*.0015))
};
canvas.oncontextmenu=e=>e.preventDefault();
let moved=false,start,navigating=false;
canvas.onpointerdown=e=>{
 if(popup||(!expanded&&inspector)){panel('');return}
 canvas.setPointerCapture(e.pointerId);const p=pos(e);pointers.set(e.pointerId,p);
 moved=pointers.size>1;start=p;
 if(areaMode){
  navigating=moved||!!(e.buttons&6)||areaMode.done;
  if(!areaMode.done)areaMode.end=null;
  if(!navigating)areaMode.origin=areaMode.anchor||world(p);
  paint();return
 }
 navigating=moved||!!(e.buttons&6)||(penOnly&&e.pointerType==='touch');if(navigating){drag=ghost=null;return}
 aim(...p,e.pointerType!=='touch');
 if(base&&tool==='배율'){
  const [x,y]=screen(...base),radius=Math.hypot(p[0]-x,p[1]-y);
  if(radius>=4)drag={x,y,radius,factor:1}
 }
};
canvas.onpointermove=e=>{
 const id=e.pointerId,[x,y]=pos(e),prev=pointers.get(id);
 if(prev){
 const old=pointers.size===2&&pinch();pointers.set(id,[x,y]);
 if(old){const [a,b,d]=pinch();scaleAt(old[0],old[1],d/Math.max(1,old[2]));dx+=a-old[0];dy+=b-old[1];paint();return}
 const u=x-prev[0],v=y-prev[1];moved ||= Math.hypot(x-start[0],y-start[1])>4;
 if(areaMode&&!navigating){
  areaMode.end=world([x,y]);paint();return
 }
 if(is3()){preset=null;markView();yaw+=u*.012;pitch=Math.max(Math.PI/36,Math.min(85*Math.PI/180,pitch+v*.01));paint()}
 else if(navigating){dx+=u;dy+=v;point=snap=null;paint()}
 else if(!instructions()&&tool!=='선택'&&e.pointerType!=='pen'){dx+=u;dy+=v}
 }
 if(areaMode){
  if(!prev&&areaMode.anchor&&!areaMode.done&&!pointers.size){
   areaMode.end=world([x,y]);paint()
  }
  return
 }
 if(prev&&navigating)return;
 aim(x,y,e.pointerType!=='touch')
};
canvas.onpointerup=e=>{
 if(areaMode){
  if(pointers.delete(e.pointerId)&&!navigating&&!pointers.size)markArea(pos(e));
  return
 }
 if(!pointers.delete(e.pointerId)||navigating||is3()||pointers.size||!point)return;
 const p=world(point);
 if(isCorner()){point=pos(e);pickEdge();return}
 if(tool==='연장'){notifyPdf('연장 동작 미리보기 · 원본 유지');return}
 if(tool==='문자'){writeText(p);return}
 if(editing()){
  if(selected<0){selected=hit(p);ui();return}
  if(!base){base=p;ui();return}
  if(tool==='배율'&&(!moved||!drag)){drag=ghost=null;scaleForm();return}
  if(ghost&&commit(ghost)){resetEdit();ui()}
  else{drag=ghost=null;paint()}
  return
 }
 if(!moved){
  const i=tool==='선택'?hit(p):snap?.i;
  if(i>=0){example=null;allSelected=false;selected=i;choose('Edit')}
 }
};
canvas.onpointercancel=e=>{pointers.delete(e.pointerId);if(areaMode&&!areaMode.done)areaMode.end=null;drag=ghost=point=snap=null;paint()};
canvas.onpointerleave=()=>{if(!pointers.size){point=snap=null;paint()}};
new ResizeObserver(()=>{
 const oldScale=s;
 W=canvas.clientWidth;H=canvas.clientHeight;
 if(oldScale&&(zoom!==1||dx||dy))zoom=Math.max(.35,Math.min(6,oldScale/fitScale()));
 point=snap=null;
 const d=window.devicePixelRatio||1;canvas.width=Math.round(W*d);canvas.height=Math.round(H*d);c.setTransform(d,0,0,d,0,0);paint()
}).observe(canvas);
layout();
if(expanded)panel('속성');
new ResizeObserver(layout).observe(frame);

// 한 번의 재생에 같은 시계를 공유하고 종료 즉시 원래 작업 화면으로 복귀한다.
const launch=$('launch'), preview=$('previewMotion'), mark=$('brand').cloneNode(true);
mark.removeAttribute('id');
launch.querySelector('.signature').prepend(mark);
const reduced=matchMedia('(prefers-reduced-motion: reduce)');
let clips=[];
function finishLaunch(){
 if(launch.hidden)return;
 launch.hidden=true;
 for(const clip of clips)clip.cancel();
 clips=[];
 for(const child of frame.children)child.inert=false;
 preview.focus({preventScroll:true});
}
launch.onclick=finishLaunch;
reduced.onchange=finishLaunch;
document.addEventListener('visibilitychange',()=>{if(document.hidden)finishLaunch()});
preview.onclick=()=>{
 finishLaunch();
 if(reduced.matches)return;
 for(const child of frame.children)child.inert=child!==launch;
 launch.hidden=false;
 launch.focus({preventScroll:true});
 function play(node,frames,delay,duration,easing='cubic-bezier(.2,0,0,1)'){
  const clip=node.animate(frames,{delay,duration,easing,fill:'both'});
  clips.push(clip);
  return clip;
 }
 const part=name=>launch.querySelector('.'+name);
 play(part('blueprint'),{opacity:[0,1]},0,220);
 for(const [name,start] of [['frame',150],['ring',320]]){
  const path=part(name), length=path.getTotalLength();
  path.style.strokeDasharray=length;
  play(path,{strokeDashoffset:[length,0]},start,620-start);
 }
 play(part('corner'),{opacity:[0,1]},150,120);
 play(part('guide'),{opacity:[0,1]},320,180);
 const core=part('core');
 core.style.transformOrigin='68px 50px';
 play(core,{opacity:[0,1,1],transform:['scale(.6)','scale(1.35)','scale(1)']},440,180,'ease-in-out');
 for(const name of ['letters','bars','wordmark'])
  play(part(name),{opacity:[0,1],transform:['translateY(4px)','translateY(0)']},520,300);
 play(launch,{opacity:[1,0]},820,280,'ease-in-out').onfinish=finishLaunch;
};

// 설정은 적용 전까지 분리된 초안에 보관한다.
const settings=$('settings'), options=$('options'), categories=$('categories');
const sections=['도면 기본값','입력 및 화면','파일 및 저장','안드로이드 기본 앱 연결','초기화 및 정보','PDF 내보내기'];
let draft;
function persistPrefs(){
 try{localStorage.setItem(storageKey,JSON.stringify(prefs));return true}catch{return false}
}
function sizePrefs(){settings.classList.toggle('phone',frame.clientWidth<600);
 if(categories.lastChild)categories.lastChild.lastChild.textContent=frame.clientWidth<600?'PDF':'PDF 내보내기'}
new ResizeObserver(sizePrefs).observe(frame);
function openPrefs(){
 if(settings.open)return;
 const opener=document.activeElement;
 settings.onclose=()=>{(opener.isConnected&&opener!==document.body?opener:$('top').querySelector('button')).focus({preventScroll:true})};
 draft=structuredClone(prefs);
 popup='';sheet();
 sizePrefs();
 categories.replaceChildren();
 sections.forEach((name,i)=>{
  const b=button(categories,name,()=>showSection(i),false,i===5&&frame.clientWidth<600?'PDF':name,['격자','Draw','open','접기','settings','PDF'][i]);
  b.removeAttribute('aria-pressed');
 });
 settings.showModal();
 showSection(0);
}
function showSection(index){
 [...categories.children].forEach((b,i)=>b.setAttribute('aria-current',String(i===index)));
 categories.children[index].scrollIntoView({block:'nearest',inline:'nearest'});
 $('prefsStatus').textContent='';
 options.replaceChildren();options.classList.toggle('pdf',index===5);
 function line(tag,label,host=options){
  const el=document.createElement(tag);el.textContent=label;host.append(el);return el
 }
 line('h3',sections[index]);
 function choices(key,title,values=allowedNumbers[key]){
  const labels=pdfLabels[key];
  if(labels)values=Object.keys(labels);
  const multi=key==='snaps';
  const group=line('fieldset','');
  line('legend',title,group);
  const list=line('div','',group);
  function refresh(){
   [...list.children].forEach((b,i)=>{
    const on=multi?draft.snaps.includes(values[i]):draft[key]===values[i];
    b.classList.toggle('active',on);b.setAttribute('aria-pressed',on);
    b.textContent=((multi||labels)&&on?'✓ ':'')+(labels?.[values[i]]??values[i])
   });
  }
  for(const value of values)button(list,labels?.[value]??String(value),()=>{
   if(!multi)draft[key]=value;
   else draft.snaps=draft.snaps.includes(value)?draft.snaps.filter(x=>x!==value):[...draft.snaps,value];
   if(multi&&['직교','극좌표'].includes(value)&&draft.snaps.includes(value)){
    draft.snaps=draft.snaps.filter(x=>x!==(value==='직교'?'극좌표':'직교'));
   }
   refresh();updateSummary();
   if(key==='coordinateDecimals')$('prefsStatus').textContent='X '+(12.345).toFixed(value)+' mm';
  },false,String(value),'');
  refresh();
 }
 function toggle(key,name,hint){
  const b=line('button','');b.setAttribute('role','switch');
  b.setAttribute('aria-checked',draft[key]);line('span',name,b);
  b.onclick=()=>{draft[key]=!draft[key];b.setAttribute('aria-checked',draft[key]);updateSummary()};
  line('p',hint);
 }
 let summary;
 function updateSummary(){if(summary)summary.textContent=pdfSummary(draft)}
 switch(index){
 case 5:
  summary=line('div','');summary.className='pdfSummary';summary.setAttribute('role','status');updateSummary();
  choices('pdfScope','기본 출력 범위');
  line('p','파일 메뉴의 ‘PDF로 내보내기’에 적용됩니다.');
  choices('pdfOrientation','용지 방향');
  line('p','자동으로 설정하면 출력 범위에 따라 A4 방향을 정합니다.');
  toggle('pdfShowFrame','도면틀 및 표제란 포함','끄면 표제란 없이 사방에 10 mm 여백을 둡니다.');
  choices('pdfColorMode','인쇄 색상');
  line('p','컬러는 흰 종이에 맞춰 색을 보정하고, 흑백은 모든 선과 문자를 한 색으로 인쇄합니다.');
  break;
 case 0:
  toggle('showGrid','격자 표시','2D와 3D에 함께 적용됩니다. 스냅은 유지됩니다.');
  line('p','그리드·스냅·돌출은 새 도면부터 적용됩니다.');
  choices('gridStepMm','기본 그리드 간격 (mm)');
  choices('snaps','기본 스냅 프리셋 · 복수 선택',snapNames);
  choices('textHeightMm','기본 문자 높이 (mm)');
  choices('extrusionHeightMm','기본 3D 돌출 높이 (mm)');
  choices('coordinateDecimals','좌표 표시 소수점');break;
 case 1:
  toggle('haptics','햅틱 피드백','스냅 지점에 닿을 때 진동으로 알립니다.');
  toggle('penOnly','펜으로만 그리기','손가락으로는 화면을 이동하거나 확대합니다.');
  toggle('launchMotion','실행 시 로고 모션 재생','외부 파일을 열거나 모션 줄이기를 사용하면 생략합니다.');break;
 case 2:
  toggle('autosaveEnabled','백그라운드 자동 저장','앱을 벗어날 때 복구 사본을 저장합니다. 원본은 변경되지 않습니다.');
  line('p','웹 시안에서는 설정값만 브라우저에 저장합니다.');break;
 case 3:{
  line('p','파일 관리자의 연결 프로그램에서 dodoCAD를 선택하세요.');
  const badges=line('div','');badges.className='formats';
  for(const ext of ['.dwg','.dxf','.dodo.json'])line('code',ext,badges);
  const open=line('button','안드로이드 기본 앱 설정 열기');
  const guide=line('p','');guide.setAttribute('role','status');
  open.onclick=()=>guide.textContent='웹 시안 · Android에서 앱 정보 → 기본으로 열기를 확인하세요. 파일을 열 때 dodoCAD → 항상 항목이 보이면 선택하세요.';break}
 case 4:
  line('p','dodoCAD V10 시안');
  line('p','열기 · DWG (R12~R2018+), DXF, dodoCAD JSON');
  line('p','저장 · dodoCAD JSON　내보내기 · DXF, PDF, STL');
  line('button','설정 초기화').onclick=()=>{
   $('resetPrefs').returnValue='';$('resetPrefs').showModal()
  };
 }
 options.scrollTop=0;
}
$('resetPrefs').onclose=()=>{
 if($('resetPrefs').returnValue==='reset'){
  draft=structuredClone(defaults);$('prefsStatus').textContent='초기화됨 · 적용 전';
 }
};
$('cancelPrefs').onclick=$('closePrefs').onclick=()=>settings.close();

$('savePrefs').onclick=()=>{
 prefs=draft;grid=prefs.showGrid;penOnly=prefs.penOnly;
 const saved=persistPrefs();
 settings.close();ui();
 $('help').textContent=saved?'설정을 적용했습니다. Ctrl+, 로 다시 열기':'저장소 사용 불가 · 이번 세션에만 적용했습니다.';
};
$('drawing').onchange=async e=>{
 const file=e.target.files[0];e.target.value='';
 if(!file)return;
 if(!file.size||file.size>128*1024*1024){
  panel('');$('help').textContent=file.size?'128 MiB 이하 파일을 선택하세요.':'파일이 비어 있습니다.';return
 }
 const reader=file.stream().getReader();
 try{
  let format='DXF',head='';
  const decoder=new TextDecoder('utf-8',{ignoreBOM:true});
  while(true){
   const {value,done}=await reader.read();
   if(done)break;
   head+=decoder.decode(value,{stream:true});
   if(head.length>=6&&head.startsWith('AC10')){format='DWG';break}
   if(head.replace(/^[ \r\n\t]+/,'').startsWith('{')){format='dodoCAD JSON';break}
   if(head.replace(/^[ \r\n\t]+/,'')&&head.length>=6)break;
   if(!head.replace(/^[ \r\n\t]+/,''))head=' ';
  }
  panel('');$('help').textContent='시안 · '+file.name+' · '+format+' 판별만 수행, 도면 유지';
 }catch{ $('help').textContent='파일을 읽을 수 없습니다.' }
 finally{await reader.cancel()}
};

// PDF 영역은 화면 픽셀이 아닌 도면의 두 점(mm)으로 유지한다.
const capture=$('capture'),measure=$('measure'),pdfFile=$('pdfFile');
let noticeTimer;
function notifyPdf(message){
 clearTimeout(noticeTimer);
 const box=$('notice');box.textContent=message;box.hidden=false;
 noticeTimer=setTimeout(()=>box.hidden=true,3200)
}
function lockEditing(active){
 for(const id of ['top','tabs','tools','dock'])$(id).inert=active;
 capture.hidden=!active;
 $('notice').hidden=measure.hidden=true;
 pointers.clear()
}
// 캡처를 끝내면 이번 출력에만 쓰던 세 옵션도 함께 폐기한다.
const quickOptions=[
 ['orientation','용지 방향','pdfOrientation',['auto','landscape','portrait'],['A4 자동','가로','세로']],
 ['borderMode','도면틀','pdfShowFrame',[true,false],['도면틀','무틀']],
 ['ink','인쇄 색상','pdfColorMode',['color','monochrome'],['컬러','흑백']]
];
function updateQuick(){
 for(const [id,name,key,values,labels] of quickOptions){
  const chip=$(id),index=values.indexOf(areaMode.options[key]);
  chip.textContent=labels[index];
  chip.setAttribute('aria-label',name+', '+labels[index]);
  chip.title='이번 출력만 · '+name+' 변경';
  chip.onclick=()=>{
   areaMode.options[key]=values[(index+1)%values.length];
   updateQuick()
  }
 }
}
function startPdf(scope){
 popup='';sheet();
 if(scope==='selection'&&(selected<0||!items[selected]||!layer(selected).show)){notifyPdf('내보낼 객체를 먼저 선택하세요');return}
 if(scope!=='region'){openPdfFile(scope);return}
 const previous={tab,tool,selected,inspector,base,ghost,zoom,dx,dy};
 if(is3())choose('Draw');
 inspector='';base=ghost=point=snap=drag=null;tool='PDF 영역 지정';
 const {pdfOrientation,pdfShowFrame,pdfColorMode}=prefs;
 areaMode={previous,options:{pdfOrientation,pdfShowFrame,pdfColorMode}};
 history.pushState({pdfArea:true},'');
 lockEditing(true);resetArea();ui()
}
function resetArea(){
 areaMode={previous:areaMode.previous,options:areaMode.options,done:false};
 $('captureInfo').textContent='PDF로 내보낼 영역을 드래그하거나 두 모서리를 탭하세요';
 $('quick').hidden=$('saveArea').hidden=$('retryArea').hidden=true;
 $('notice').hidden=true;
 $('exitArea').focus({preventScroll:true});paint()
}
function finishArea(saved){
 const previous=areaMode.previous;
 areaMode=null;lockEditing(false);
 if(history.state?.pdfArea)history.back();
 inspector=expanded?previous.inspector:'';
 if(saved)choose('Draw','선택');
 else{
  ({tab,tool,selected,base,ghost}=previous);
  if(is3())({zoom,dx,dy}=previous);
  ui()
 }
 $('top').firstChild.focus({preventScroll:true})
}
window.addEventListener('popstate',()=>{
 if(!areaMode)return;
 if(pdfFile.open){
  pdfFile.close();history.pushState({pdfArea:true},'')
 }else finishArea(false)
});
function extent(){
 const {origin,end}=areaMode;
 return origin.map((v,i)=>Math.abs(v-end[i]))
}
function dimensions(){
 return extent().map(v=>v>0&&v<.01?'<0.01':Number(v.toFixed(2))).join(' × ')+' mm'
}
function markArea(p){
 if(!areaMode.anchor&&!moved&&Math.hypot(p[0]-start[0],p[1]-start[1])<=4){
  areaMode.anchor=areaMode.origin;areaMode.end=null;
  $('captureInfo').textContent='반대쪽 모서리를 탭하세요';paint();return
 }
 areaMode.end=world(p);
 if(extent().some(n=>!Number.isFinite(n)||n<=1e-6)){
  resetArea();notifyPdf('영역이 너무 작습니다. 더 넓게 지정하세요');return
 }
 areaMode.done=true;updateQuick();
 $('captureInfo').textContent='선택 영역 '+dimensions();
 $('quick').hidden=$('saveArea').hidden=$('retryArea').hidden=false;
 $('saveArea').focus({preventScroll:true});paint()
}
function drawArea(){
 const {origin,anchor,end,done}=areaMode;
 measure.hidden=!end||done;
 if(!end&&!anchor)return;
 const [x,y]=screen(...origin);
 c.save();c.fillStyle=c.strokeStyle='#50e4cf';
 if(end){
  const [u,v]=screen(...end);
  const left=Math.min(x,u),right=Math.max(x,u),top=Math.min(y,v),bottom=Math.max(y,v);
  // 마스크만 화면에 자른다. 화면 밖 모서리를 가장자리로 옮기지 않는다.
  const clipX=n=>Math.max(0,Math.min(W,n)),clipY=n=>Math.max(0,Math.min(H,n));
  const l=clipX(left),r=clipX(right),t=clipY(top),b=clipY(bottom);
  c.fillStyle='#05090d';c.globalAlpha=.42;
  c.fillRect(0,0,W,t);c.fillRect(0,b,W,H-b);
  c.fillRect(0,t,l,b-t);c.fillRect(r,t,W-r,b-t);
  c.fillStyle='#50e4cf';c.globalAlpha=.08;c.fillRect(l,t,r-l,b-t);
  c.globalAlpha=done?1:.78;c.lineWidth=2;c.setLineDash([7,4]);
  c.strokeRect(left,top,right-left,bottom-top);
  c.globalAlpha=1;
  for(const a of [left,right])for(const y of [top,bottom]){
   c.fillStyle='#50e4cf';c.fillRect(a-4,y-4,8,8);
   if(done){c.fillStyle='#092126';c.fillRect(a-2,y-2,4,4)}
  }
  if(!done){
   measure.textContent=dimensions();
   measure.style.left=Math.max(4,Math.min(W-measure.offsetWidth-4,u+12))+'px';
   measure.style.top=Math.max(capture.offsetTop+capture.offsetHeight+4,Math.min(H-36,v-40))+'px'
  }
 }else c.fillRect(x-4,y-4,8,8);
 c.restore()
}
function openPdfFile(scope){
 if(scope==='region'&&!areaMode?.done){notifyPdf('PDF로 내보낼 영역을 먼저 지정하세요');return}
 $('fileSummary').textContent=pdfSummary(scope==='region'?areaMode.options:prefs,scope==='region'?'선택 영역 '+dimensions():pdfLabels.pdfScope[scope]);
 pdfFile.returnValue='';pdfFile.querySelector('form').reset();pdfFile.showModal()
}
$('exitArea').onclick=()=>finishArea(false);
$('retryArea').onclick=resetArea;
$('saveArea').onclick=()=>openPdfFile('region');
$('dismissFile').onclick=()=>pdfFile.close();
pdfFile.onclose=()=>{
 if(pdfFile.returnValue!=='save')return;
 if(areaMode)finishArea(true);else choose('Draw','선택');
 notifyPdf('저장 미리보기를 마쳤습니다')
};

// 브래킷의 네 묶음과 사용자가 배치한 문자를 선택 단위로 사용한다.
function selectAll(){
 resetEdit();if(isCorner())values[0]=previousLength;tab='Draw';tool='선택';
 const ids=items.map((_,i)=>i).filter(i=>layer(i).show&&!layer(i).lock);
 allSelected=ids.length>1;selected=ids.length===1?ids[0]:-1;
 inspector=lastPanel='속성';ui()
}
function boundsOf(ids){
 const points=ids.flatMap(i=>{
  const t=items[i],m=matrix(i);
  if(i===0)return corners.map(p=>mapPoint(m,...p));
  if(i<4){
   const [a,b]=[[0,0],[71,36],[90,52],[80,45]][i];
   return [[a,b],[-a,b],[a,-b],[-a,-b]].map(p=>mapPoint(m,...p))
  }
  const [lines,w,h]=labelBox(t),y=-(lines.length-1)*h;
  const local=m.translate(t.x,t.y).rotate(t.angle);
  return [[0,y],[w,y],[0,t.size],[w,t.size]].map(p=>mapPoint(local,...p))
 });
 const axis=k=>{const values=points.map(p=>p[k]),lo=Math.min(...values),hi=Math.max(...values);return [hi-lo,(lo+hi)/2]};
 const [width,cx]=axis(0),[height,cy]=axis(1);
 return {width,height,cx,cy}
}
function numeric(host,name,title,value){
 const label=document.createElement('label'),input=document.createElement('input');
 label.textContent=title;input.type='number';input.step='any';input.required=true;
 input.name=name;input.defaultValue=String(value);label.append(input);host.append(label);return input
}
function renderProperties(host){
 const ids=selection(),n=ids.length,i=ids[0],t=items[i],box=document.createElement('form');
 box.className='properties';host.append(box);
 if(example){renderExample(box);return}
 if(!n){
  box.innerHTML='<h3>선택한 객체가 없습니다</h3><small>그리기 → 선택에서 도면의 외곽이나 볼트 홀을 탭하세요.</small>';
  const all=button(box,'전체 선택 (Ctrl+A)',selectAll,false,'전체 선택 (Ctrl+A)','');
  all.type='button';all.className='primary';examples(box);
  if(!items.some((_,j)=>layer(j).show&&!layer(j).lock)){
   all.disabled=true;box.querySelector('small').textContent='선택할 수 있는 객체가 없습니다.'
  }
  return
 }
 const kind=j=>['사각형','원','직선','치수'][j]||'문자';
 const bounds=boundsOf(ids),fmt=x=>x.toFixed(2);
 box.innerHTML='<h3></h3><div class="summary"></div><small>전체 경계</small><strong>'+fmt(bounds.width)+' × '+fmt(bounds.height)+' mm</strong>'+
 '<label>소속 레이어<div><i></i><select aria-label="소속 레이어"></select></div></label>'+
 '<label class="switch"><input type="checkbox">보조선 <small></small></label><small>보조선은 돌출 단면에서 제외됩니다.</small>'+
 '<div class="pair"></div><small role="alert"></small>';
 box.querySelector('h3').textContent=n>1?n+'개 선택':kind(i);
 const chips=box.querySelector('.summary');
 for(const k of new Set(ids.map(kind))){
  const chip=document.createElement('b');
  chip.textContent=n>1?k+' '+ids.filter(j=>kind(j)===k).length+'개':layersOfSample(i);
  chips.append(chip)
 }
 function layersOfSample(j){return ['외곽 묶음','볼트 홀 묶음','중심선 묶음','치수 묶음'][j]||'여러 줄 입력 가능'}
 const list=box.querySelector('select'),check=box.querySelector('input'),mixed=ids.some(j=>items[j].layer!==t.layer);
 if(mixed)list.add(new Option('혼합','',true,true));
 for(const l of layers){
  const opt=new Option(l.name+(l.lock?' · 잠김':!l.show?' · 숨김':''),l.id,false,!mixed&&l.id===t.layer);
  opt.disabled=l.lock||!l.show;list.add(opt)
 }
 box.querySelector('i').style.background=mixed?'#8896a4':layer(i).color;
 check.checked=!!t.construction;check.indeterminate=ids.some(j=>!!items[j].construction!==check.checked);
 box.querySelector('.switch small').textContent=check.indeterminate?'혼합':check.checked?'켜짐':'꺼짐';
 function batch(key,value){
  save();for(const j of ids)items[j][key]=value;
  ui();document.querySelector('.properties '+(key==='layer'?'select':'input')).focus()
 }
 list.onchange=()=>{if(list.value!=='')batch('layer',+list.value)};
 check.onchange=()=>batch('construction',ids.some(j=>!!items[j].construction!==!!t.construction)||check.checked);
 const pair=box.querySelector('.pair'),error=box.querySelector('[role=alert]');
 const m=matrix(i),scale=Math.hypot(m.a,m.b),angle=Math.atan2(m.b,m.a)*180/Math.PI;
 const fields=[];
 function field(name,title,value){
  const el=numeric(pair,name,title,+value.toFixed(6));fields.push(el)
 }
 if(n===1){
  if(i===0){field('w','가로 (mm)',160*scale);field('h','세로 (mm)',90*Math.hypot(m.c,m.d));field('angle','회전 (°)',angle)}
  if(i===1)field('r','반지름 (mm)',7*scale);
  if(i===2){field('length','길이 (mm)',180*scale);field('angle','각도 (°)',angle)}
  if(i===3)pair.textContent='선형 치수 · 160 mm';
  if(i>=4){
   pair.innerHTML='<label>내용<textarea rows="3"></textarea></label>';
   const content=pair.querySelector('textarea');content.defaultValue=t.content;fields.push(content);
   field('height','높이 (mm)',t.size);field('angle','회전 (°)',t.angle)
  }
 }
 if(n===1&&i<2){
  const info=document.createElement('small');
  info.textContent=i===0?'면적 '+fmt(160*90*Math.abs(m.a*m.d-m.b*m.c))+' mm²':
   '둘레 '+fmt(tau*7*scale)+' mm · 면적 '+fmt(Math.PI*(7*scale)**2)+' mm²';
  pair.after(info)
 }
 const apply=document.createElement('button');apply.className='primary';apply.textContent='적용';apply.disabled=true;
 if(fields.length)box.append(apply);
 shapeButtons(box,false,i===0&&n===1);
 const array=button(box,'배열 복사',()=>openArray(n,bounds),false,'배열 복사…','복사');
 const clear=button(box,'선택 해제',()=>{resetEdit();ui()},false,'선택 해제');
 array.type=clear.type='button';array.className='outline';examples(box);
 box.oninput=()=>{
  const dirty=fields.some(f=>f.type==='number'?+f.value!==+f.defaultValue:f.value!==f.defaultValue);
  const bad=fields.some(f=>!f.value.trim()||f.type==='number'&&(!Number.isFinite(+f.value)||f.name!=='angle'&&+f.value<=0));
  error.textContent=bad?'내용과 숫자를 확인하세요. 길이와 크기는 0보다 커야 합니다.':'';
  for(const b of box.querySelectorAll('.examples button,[aria-keyshortcuts=X]'))b.disabled=dirty||(b.hasAttribute('aria-keyshortcuts')&&!(i===0&&n===1));
  apply.disabled=!dirty||bad;array.disabled=list.disabled=check.disabled=dirty
 };
 box.onsubmit=e=>{
  e.preventDefault();if(apply.disabled)return;
  save();const [a,b,d]=fields.map(f=>+f.value);
  if(i>=4){t.content=fields[0].value;t.size=b;t.angle=d}
  else{
   const next=new DOMMatrix().translate(m.e,m.f).rotate(i===0?d:i===1?angle:b)
    .scale(i===0?a/160:i===1?a/7:a/180,(m.a*m.d<m.b*m.c?-1:1)*(i===0?b/90:i===1?a/7:a/180));
   t.m=[next.a,next.b,next.c,next.d,next.e,next.f]
  }
  ui();notifyPdf('속성을 적용했습니다')
 }
}
function openArray(n,{cx,cy}){
 const modal=$('arrayDialog'),form=$('arrayForm'),tabs=modal.querySelectorAll('nav button');
 const rect=$('rectFields'),polar=$('polarFields');
 rect.replaceChildren();polar.replaceChildren();
 for(const args of [['rows','행 수',2],['cols','열 수',3],['dx','가로 간격 (mm)',20],['dy','세로 간격 (mm)',20]])numeric(rect,...args);
 for(const args of [['cx','중심 X (mm)',cx],['cy','중심 Y (mm)',cy],['count','총 개수',6],['angleDeg','전체 각도 (°)',360]])numeric(polar,...args);
 $('rotateItems').checked=true;
 function update(){
  const [a,b,c,d]=Array.from((rect.hidden?polar:rect).querySelectorAll('input'),el=>el.valueAsNumber);
  const total=rect.hidden?c:a*b,extra=(total-1)*n;
  let error='';
  if(![a,b,c,d].every(Number.isFinite))error='모든 칸에 숫자를 입력하세요.';
  else if(rect.hidden){
   if(!Number.isSafeInteger(c)||c<2)error='총 개수는 2 이상의 정수로 입력하세요.';
   else if(!d||Math.abs(d)>360)error='전체 각도는 0°를 제외한 −360°~360°로 입력하세요.'
  }else if(![a,b].every(v=>Number.isSafeInteger(v)&&v>=1))error='행과 열은 1 이상의 정수로 입력하세요.';
  else if(total===1)error='행 또는 열을 2 이상으로 늘리세요.';
  else if((a>1&&!d)||(b>1&&!c))error='복사하는 방향의 간격은 0일 수 없습니다.';
  $('arrayCount').textContent=error||!Number.isSafeInteger(extra)?'':(rect.hidden?total:a+' × '+b)+'세트 · 원본 포함 총 '+total*n+'개 · '+extra+'개 추가';
  if(!error&&rect.hidden&&!$('rotateItems').checked&&a===cx&&b===cy)error='객체가 겹칩니다. 배열 중심을 옮기거나 함께 회전하세요.';
  if(extra>500&&Number.isFinite(total))error='사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.';
  $('arrayError').textContent=error;form.querySelector('.primary').disabled=!!error;
  return extra
 }
 function mode(circle){
  rect.hidden=circle;polar.hidden=$('rotateItems').parentElement.hidden=!circle;
  tabs.forEach((b,i)=>{b.classList.toggle('active',!!i===circle);b.setAttribute('aria-pressed',!!i===circle)});
  update()
 }
 tabs[0].onclick=()=>mode(false);tabs[1].onclick=()=>mode(true);
 form.oninput=update;$('arrayCancel').onclick=()=>modal.close();
 form.onsubmit=e=>{e.preventDefault();const count=update();if(!$('arrayError').textContent){modal.close();notifyPdf(count+'개 추가 예정 · 배열 미리보기 완료')}};
 mode(false);modal.style.width=Math.min(frame.clientWidth,480)+'px';modal.showModal()
}

// 속성 연습은 원본 브래킷과 분리해 모서리 도구를 언제든 다시 시험할 수 있다.
function examples(box){
 const group=document.createElement('section');group.className='examples';
 group.innerHTML='<small>속성 연습 · 원본 유지</small>';
 box.append(group);
 for(const [type,label,icon] of [['parts','선·호','선'],['arc','원호','호'],['poly','폴리선','폴리선']]){
  const b=button(group,label+' 예제',()=>{
   if(isCorner())choose('Draw','선택');
   inspector='속성';resetEdit();example={type,closed:true,r:28,start:25,sweep:210};ui()
  },example?.type===type,label,icon);
  b.type='button'
 }
}
function shapeButtons(box,join,explode){
 const group=document.createElement('div');group.className='shapeActions';box.append(group);
 for(const [key,label,on] of [['J','폴리선 결합',join],['X','분해',explode]]){
  const b=button(group,label,()=>{
   save();
   if(!example){example={rect:true,closed:true};selected=-1}
   example.type=key==='J'?'poly':'parts';
   inspector='속성';ui();
   document.querySelector('.shapeActions button:enabled')?.focus({preventScroll:true})
  },false,label+'<kbd>'+key+'</kbd>','');
  b.disabled=!on;b.type='button';b.setAttribute('aria-keyshortcuts',key)
 }
}
function renderExample(box){
 const ex=example,arc=ex.type==='arc',parts=ex.type==='parts',count=parts?(ex.closed?4:3):1;
 const label=arc?'원호':parts?count+'개 선택 · 직선 '+(ex.rect?count:2)+(ex.rect?'':' · 호 '+(count-2)):'폴리선 · 정점 4개';
 box.innerHTML='<h3 role="status">'+label+'</h3><svg class="detailView" viewBox="0 0 240 106" role="img" aria-label="'+label+'"></svg>';
 const svg=box.querySelector('svg');
 const dot=([x,y])=>'<circle cx="'+x+'" cy="'+y+'" r="3.5" fill="#0f141b" stroke="#71ceff" stroke-width="2"/>';
 if(arc){
  const pair=document.createElement('div');pair.className='pair';box.append(pair);
  const fields=[numeric(pair,'radiusMm','반지름 (mm)',ex.r),numeric(pair,'startDeg','시작각 (°)',ex.start),numeric(pair,'sweepDeg','회전각 (°)',ex.sweep)];
  const error=document.createElement('small');error.setAttribute('role','alert');box.append(error);
  const apply=document.createElement('button');apply.textContent='적용';apply.className='primary';box.append(apply);
  const read=()=>fields.map(f=>f.valueAsNumber);
  box.oninput=()=>{
   const [r,a,w]=read();
   const bad=!(r>0)||!Number.isFinite(a)||!(Math.abs(w)>0&&Math.abs(w)<360);
   const dirty=fields.some(f=>f.value!==f.defaultValue);
   apply.disabled=bad||!dirty;
   for(const b of box.querySelectorAll('.examples button,.outline'))b.disabled=dirty;
   error.textContent=bad?'반지름은 양수, 회전각은 0°를 제외한 −360° 초과 360° 미만입니다.':'중심 고정 · 음수는 시계 방향';
   if(bad)return;
   const xy=deg=>[120+Math.min(45,r*1.45)*Math.cos(deg*Math.PI/180),53-Math.min(45,r*1.45)*Math.sin(deg*Math.PI/180)];
   const start=xy(a%360),end=xy(a%360+w),radius=Math.min(45,r*1.45);
   svg.innerHTML='<path d="M'+start+' L120 53 L'+end+'" stroke="#648297" stroke-dasharray="4 3"/><path d="M'+start+' A'+radius+' '+radius+' 0 '+Number(Math.abs(w)>180)+' '+Number(w<0)+' '+end+'" stroke="#50e4cf" stroke-width="3"/>'+dot(start)+dot(end)+dot([120,53])
  };
  box.onsubmit=e=>{
   e.preventDefault();if(apply.disabled)return;
   save();const [r,a,w]=read();Object.assign(ex,{r,start:((a%360+Math.min(w,0))%360+360)%360,sweep:Math.abs(w)});ui();notifyPdf('원호 적용 · 반시계 기준으로 표시')
  };
  box.oninput()
 }else{
  const pts=[[58,25],[182,25],[182,81],[58,81]];
  const segments=['L182 25',ex.rect?'L182 81':'A28 28 0 0 1 182 81','L58 81',ex.rect?'L58 25':'A28 28 0 0 1 58 25'].slice(0,ex.closed?4:3);
  svg.innerHTML=parts?segments.map((d,i)=>'<path d="M'+pts[i]+d+'" stroke="'+['#71ceff','#fff28c','#c19aff','#50e4cf'][i]+'" stroke-width="3"/>').join('')+pts.map(dot).join(''):
   '<path d="M'+pts[0]+segments.join(' ')+(ex.closed?'Z':'')+'" stroke="#50e4cf" stroke-width="3" fill="'+(ex.closed?'#164042':'none')+'"/>'+dot(pts[0])+(ex.closed?'':dot(pts[3]));
  if(!parts){
   box.insertAdjacentHTML('beforeend','<label class="switch"><input type="checkbox" role="switch" '+(ex.closed?'checked':'')+'>닫힌 윤곽</label>');
   box.querySelector('input').onchange=e=>{save();ex.closed=e.target.checked;ui();document.querySelector('.properties input')?.focus()}
  }
 }
 shapeButtons(box,parts,ex.type==='poly');
 const array=button(box,'배열 복사',()=>openArray(count,{cx:0,cy:0}),false,'배열 복사…','복사');
 array.type='button';array.className='outline';
 examples(box);
 const back=button(box,'연습 종료',()=>{example=null;ui()},false,'연습 종료','');back.type='button'
}
