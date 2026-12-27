'use strict';
const $=id=>document.getElementById(id), canvas=document.querySelector('canvas'), c=canvas.getContext('2d');
const icons={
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
const defaults={pdfScope:'all',pdfOrientation:'auto',pdfShowFrame:true,pdfColorMode:'color',gridStepMm:10,textHeightMm:5,extrusionHeightMm:18,coordinateDecimals:2,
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
const tabs={Draw:['선택','선','폴리선','원','호','사각형','문자'],Edit:['이동','복사','회전','배율','대칭','옵셋','자르기','모깎기','삭제'],Measure:['거리','각도','반경','면적'],'3D':['돌출','오빗','맞춤']};
const palette=['#DCEAFA','#71CEFF','#F1B971','#50E4CF','#ACBBD0','#C19AFF','#EB96CF','#FFF28C'];
let layers=['외곽','볼트 홀','중심선','치수'].map((name,id)=>({id,name,color:palette[id],show:true,lock:false}));
let items=layers.map(l=>({layer:l.id,m:[1,0,0,1,0,0]})),active=0,nextId=4;
let stepMm=10,base=null,ghost=null,drag=null;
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
let W,H,s,ox,oy,zoom=1,dx=0,dy=0,yaw=.55,pitch=.82,h=18,tab='Draw',tool='선',grid=true,point=null,snap=null,selected=-1,popup='',field=0;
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
function fit(){zoom=1;dx=dy=0;yaw=.55;pitch=.82;point=snap=null;paint()}
function choose(t,k=tabs[t][0]){
 if(!expanded)inspector='';
 const returning=is3()&&t!=='3D'&&camera2D;
 if(is3()!==(t==='3D')){
  fresh=true;point=snap=null;
  if(returning)({zoom,dx,dy,selected}=camera2D);
  else{camera2D={zoom,dx,dy,selected};zoom=1;dx=dy=0}
 }
 base=ghost=drag=null;tab=t;tool=k;popup='';if(t!=='Edit'&&!returning)selected=-1;
 if(k==='맞춤')fit(); ui();
}
function ui(){
 const top=$('top');top.replaceChildren();
 button(top,'메뉴',()=>panel('파일'));
 top.insertAdjacentHTML('beforeend','<span id="title">Bracket_01.dxf</span><div id="modes"></div>');
 for(const m of ['2D','3D'])button($('modes'),m,()=>choose(m==='2D'?'Draw':'3D'),is3()===(m==='3D'),m,'');
 for(const [id,a,b] of [['undo',past,future],['redo',future,past]]){
 const el=button(top,id,()=>historyStep(a,b));el.id=id;el.disabled=!a.length}
 if(tablet)button(top,'펜 전용',()=>{penOnly=!penOnly;prefs.penOnly=penOnly;persistPrefs();ui();$('pen').focus()},penOnly,'펜 전용','Draw').id='pen';
 button(top,'스냅',()=>panel('스냅'),!!enabled.size&&!is3()).disabled=is3();
 if(tablet){
 const toggle=button(top,'인스펙터',()=>panel(inspector?'':lastPanel),!!inspector,'','레이어');
 toggle.setAttribute('aria-expanded',!!inspector)
 }else button(top,'레이어',()=>panel('레이어'),inspector==='레이어');
 const rail=$('rail');rail.replaceChildren();
 button(rail,'맞춤',fit);button(rail,'격자',()=>{grid=!grid;ui()},grid);
 if(!is3())button(rail,'입력',commandInput,inspector==='입력');
 $('tabs').replaceChildren();$('tools').replaceChildren();
 for(const [t,label] of Object.entries({Draw:'그리기',Edit:'편집',Measure:'측정','3D':'3D'}))button($('tabs'),label,()=>choose(t),tab===t,label,t);
 for(const k of tabs[tab])button($('tools'),k,()=>choose(tab,k),tool===k,k);
 const current=$('tools').querySelector('.active');
 if(expanded&&current){const list=$('tools');list.scrollTop=current.offsetTop-list.offsetTop-(list.clientHeight-current.offsetHeight)/2}
 else if(current)$('tools').scrollLeft=current.offsetLeft-current.parentNode.offsetLeft-($('tools').clientWidth-current.offsetWidth)/2;
 $('coords').hidden=is3();$('height').hidden=!is3();
 $('help').textContent=is3()?'드래그로 오빗 회전 · 휠로 확대 · 슬라이더로 높이 조절':'드래그로 이동 · 휠로 확대 · 좌표를 눌러 치수 입력';
 if(instructions())$('help').textContent=tool==='배율'?'기준점 지정 후 좌표를 눌러 배율 입력 · 다른 위치에서 드래그해 조절':'캔버스에서 '+instructions()+' · Esc로 취소';
 if(areaMode)$('help').textContent='두 손가락 또는 마우스 오른쪽 버튼으로 이동 · 핀치나 휠로 확대 · Esc로 취소';
 sheet();paint()
}
let fresh=false;
function panel(p){
 if(p==='레이어'||p==='입력'){
  popup='';lastPanel=p;inspector=inspector===p?'':p;fresh=p==='입력'
 }else if(p||popup){
  popup=popup===p?'':p;if(!expanded)inspector=''
 }else inspector='';
 ui()
}
const snapshot=()=>JSON.stringify({layers,items,active});
function save(){past.push(snapshot());future.length=0}
function resetEdit(){base=ghost=drag=null;point=snap=null;selected=-1}
function historyStep(a,b){
 if(!a.length)return;
 b.push(snapshot());
 ({layers,items,active}=JSON.parse(a.pop()));resetEdit();ui()
}
function toggle(l,key){save();l[key]=!l[key];resetEdit();ui()}
const dialog=$('editor');
function form(title,detail,html,submit,action='확인'){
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
 const origin=inspector?$(expanded?'dock':'panel').querySelector('button'):$('tools').querySelector('.active');
 origin?.focus({preventScroll:true});paint()
};
function addLayer(){
 let color=palette[0];
 form('레이어 추가','추가한 레이어가 활성화됩니다.',
 '<label>레이어 이름<input id="layerName" autocomplete="off"></label>색상<div class="palette" role="group" aria-label="레이어 색상"></div>',()=>{
  const name=$('layerName').value.trim();
  if(!name||layers.some(l=>l.name===name))return '중복되지 않는 이름을 입력하세요.';
  save();active=nextId++;layers.push({id:active,name,color,show:true,lock:false})
 },'추가');
 const host=dialog.querySelector('.palette');
 for(const hex of palette){
  const b=button(host,hex,()=>{
   color=hex;
   for(const el of host.children){
    const on=el===b;el.classList.toggle('active',on);el.setAttribute('aria-pressed',on);el.textContent=on?'✓':''
   }
  },hex===color,hex===color?'✓':'');
  b.setAttribute('aria-label',['외곽','볼트 홀','중심선','치수','숨은선','보조선','해치','주석'][palette.indexOf(hex)]+' '+hex);b.type='button';b.style.setProperty('--swatch',hex)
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
 for(const [id,label] of [['레이어','레이어'],['입력','키패드']]){
  button(head,label,()=>{if(inspector!==id)panel(id)},id===inspector,label,id)
 }
 button(head,'접기',()=>{inspector='';ui()})
 }else button(row(popup==='입력'?'치수 미리보기':popup),'닫기',()=>panel(''));
 if(popup==='레이어'){
 button(p,'레이어 추가',addLayer,false,'＋ 레이어 추가').className='add';
 for(const l of layers){
 const d=row('');d.className='layer';d.replaceChildren();
 const dot=document.createElement('i');dot.style.background=l.color;d.append(dot);
 const name=button(d,l.name,()=>{active=l.id;ui()},active===l.id,'','');
 name.classList.add('name');name.textContent=(l.id===active?'✓ ':'')+l.name;
 button(d,l.name+' 보기',()=>toggle(l,'show'),l.show,'','보기');
 button(d,l.name+' 잠금',()=>toggle(l,'lock'),l.lock,'','잠금');
 const del=button(d,l.name+' 삭제',()=>removeLayer(l),false,'','삭제');
 del.className='remove';del.disabled=layers.length===1;if(del.disabled)del.setAttribute('aria-label','마지막 레이어는 삭제할 수 없습니다')
 }}
 if(popup==='스냅'){
 if(tablet)button(row('격자 표시'),'격자 표시',()=>{grid=!grid;ui()},grid,grid?'ON':'OFF');
 row('그리드 간격 (mm)');
 const chips=row('');chips.replaceChildren();chips.className='chips';
 for(const n of [1,5,10,25,50])button(chips,n+' mm',()=>{stepMm=n;point=snap=null;ui()},stepMm===n,String(n))
 }
 if(popup==='스냅')for(const type in colors){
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
 if(is3())row('돌출 높이 (mm)');else{const d=row('');for(let i=0;i<4;i++)button(d,fields[i],()=>{field=i;fresh=true;sheet()},field===i,fields[i],'');
 }
 const v=row('');v.className='value';v.firstChild.textContent=(is3()?heightDraft:values[field])||'—';
 const keys=row('');keys.id='keys';keys.replaceChildren();
 for(const key of '7 8 9 ⌫ 4 5 6 Tab 1 2 3 − 0 . , Enter'.split(' '))button(keys,key,()=>input(key),false,key).disabled=is3()&&['Tab','−',','].includes(key);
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
 const parts=v.replace(/^@/,'').split(',');
 if(parts.length!==(field<2?1:2)||parts.some(x=>!x||!Number.isFinite(+x))||(!field&&+v<=0)){document.querySelector('.value span').textContent='입력값 확인';return}
 panel('');return
 }else{
 if(fresh&&k!=='⌫')v=field===3?'@':'';
 fresh=false;
 if(k==='⌫')v=v.slice(0,-1);
 else if(v.length<19)v+=k==='−'?'-':k;
 values[field]=field===3&&!v?'@':v}
 if(instructions())$('help').textContent=tool==='배율'?'기준점 지정 후 좌표를 눌러 배율 입력 · 다른 위치에서 드래그해 조절':'캔버스에서 '+instructions()+' · Esc로 취소';
 sheet();paint()
}
document.onkeydown=e=>{
 if(!launch.hidden){if(e.key==="Escape")finishLaunch();return}
 if(dialog.open||$('settings').open||$('pdfFile').open)return;
 if(areaMode){if(e.key==='Escape')finishArea(false);return}
 if(e.ctrlKey&&e.key===','&&!e.altKey&&!e.shiftKey){e.preventDefault();if(!e.repeat)openPrefs();return}
 if(e.key==='Escape'){if(popup||inspector)panel('');else choose('Draw','선택')}
 else if(!popup&&inspector==='입력'&&/^(Backspace|Tab|Enter|[0-9.,-])$/.test(e.key)){e.preventDefault();input(e.key==='Backspace'?'⌫':e.key)}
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
function color(i){return layer(i).lock?'#718399':selected===i?'#fff28c':layer(i).color}
function dim(a,b,offset,label){
 const col=color(3),[x,y]=screen(...a),[u,v]=screen(...b),len=Math.hypot(u-x,v-y);
 c.save();c.translate(x,y);c.rotate(Math.atan2(v-y,u-x));
 for(const [t,d] of [[0,1],[len,-1]]){
 line([t,Math.sign(offset)*4],[t,offset+Math.sign(offset)*6],col);
 c.beginPath();c.moveTo(t,offset);c.lineTo(t+d*9,offset-3);c.lineTo(t+d*9,offset+3);c.fillStyle=col;c.fill()}
 line([0,offset],[len,offset],col);
 const w=label.length*8+10;c.fillStyle='#0f141b';c.fillRect((len-w)/2,offset-10,w,20);text(label,len/2,offset,col,13);c.restore()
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
 c.strokeStyle=color(i);c.lineWidth=(selected===i?3:w)/s;c.stroke(p)}
 c.restore();
 if(group===2){
 const center=(a,b)=>line(screen(...a),screen(...b),color(2),1,[12,4,2,4]);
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
function instructions(){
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
  if(selected===i){c.strokeStyle=color(i);c.lineWidth=1/s;c.strokeRect(0,-t.size,w,h*lines.length)}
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
 if(point){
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
function model(){
 const a=Math.cos(yaw)*s,b=Math.sin(yaw)*s,q=Math.sin(pitch),z=Math.cos(pitch)*s;
 const transformed=(path,i)=>{const p=new Path2D();p.addPath(path,matrix(i));return p};
 const outline=transformed(outer,0),channel=transformed(slot,0),holes3=transformed(bore,1);
 const face=compound(outline,channel,...(layer(1).show?[holes3]:[]));
 c.save();c.translate(ox,oy+h*z/2);
 if(grid){
 const p=(x,y)=>[a*x-b*y,(-b*x-a*y)*q];
 for(let i=-400;i<=400;i+=stepMm){
 line(p(i,-400),p(i,400),i?'#1c2a37':'#376552');line(p(-400,i),p(400,i),i?'#1c2a37':'#734449')}}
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
 if(layer(1).show){c.strokeStyle=layer(1).lock?'#667381':'#163a57';c.lineWidth=1.5/s;c.stroke(holes3);c.stroke(transformed(ring,1))}
 c.restore();c.restore()
}
function fitScale(){
 const small=H<340&&!narrow();
 return Math.max(.1,Math.min((W-(narrow()?78:150))/190,(H-(small?87:142))/(is3()?175:105)))
}
function paint(){
 if(!W)return;
 const small=H<340&&!narrow();
 s=zoom*fitScale();
 s=Math.max(.1,s);ox=W/2+dx-(narrow()&&!expanded?7:0);oy=H/2+dy-(small?0:12);
 c.clearRect(0,0,W,H);
 if(is3())model();else drawing();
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
  const count=selected>=0?'1개 선택':'';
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
 if(is3()){yaw+=u*.012;pitch=Math.max(.2,Math.min(1.52,pitch+v*.01));paint()}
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
  if(i>=0){selected=i;choose('Edit')}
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
if(expanded)panel('레이어');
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
  line('p','dodoCAD V7 시안');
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
settings.onclose=()=>$('top').querySelector('button').focus({preventScroll:true});
$('savePrefs').onclick=()=>{
 prefs=draft;penOnly=prefs.penOnly;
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
