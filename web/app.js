const $ = selector => document.querySelector(selector);

async function loadRelease() {
  if (location.protocol === 'file:') return;
  try {
    const response = await fetch('./release.json');
    if (!response.ok) return;
    const data = await response.json();
    const repo = 'https://github.com/dododo-lab/dodoCAD/releases/';
    const allowedDownload = url => typeof url === 'string' && (url.startsWith('./downloads/') || url.startsWith(repo));
    if (!allowedDownload(data.apkUrl) || !allowedDownload(data.sha256Url)
        || typeof data.releaseUrl !== 'string' || !data.releaseUrl.startsWith(repo)
        || !/^[a-f0-9]{64}$/.test(data.sha256)) return;
    const android = data.minAndroid.replace(' (API', '+ (API');
    const abis = document.createElement('span');
    abis.textContent = data.abis.join(' / ');
    const minimum = document.createElement('span');
    minimum.textContent = android;
    $('#apk').href = data.apkUrl;
    $('#checksum').href = data.sha256Url;
    $('#release').href = data.releaseUrl;
    $('#hash').textContent = data.sha256;
    $('#meta').replaceChildren(data.tag, ' · ', data.sizeHuman, ' · ', abis, ' · ', minimum);
    $('.version').textContent = data.tag.split('-')[0];
    $('#adb').textContent = 'adb install -r ' + data.fileName;
  } catch {
    // 오프라인에서는 HTML에 포함된 릴리스 정보를 유지한다.
  }
}
loadRelease();

const menu = $('#menu');
const closeMenu = () => menu.setAttribute('aria-expanded', 'false');
menu.onclick = () => menu.setAttribute('aria-expanded', menu.getAttribute('aria-expanded') !== 'true');
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) closeMenu();
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.getAttribute('aria-expanded') === 'true') {
    closeMenu();
    menu.focus();
  }
});
const links = [...document.querySelectorAll('nav a[href^="#"]')];
function updateNav() {
  const current = links.filter(a => $(a.hash).getBoundingClientRect().top <= 110).pop();
  for (const a of links) {
    if (a === current) a.setAttribute('aria-current','location');
    else a.removeAttribute('aria-current');
  }
}
window.addEventListener('scroll', updateNav, {passive:true});
updateNav();

let toastTimer;
function notify(message) {
  const status = $('[role=status]');
  status.textContent = message;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => status.textContent = '', 2000);
}
for (const button of document.querySelectorAll('[data-copy]')) {
  const code = document.getElementById(button.dataset.copy);
  button.setAttribute('aria-label', (code.id === 'hash' ? 'SHA-256' : 'ADB 명령어') + ' 복사');
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(code.textContent);
    } catch {
      const selection = getSelection();
      selection.selectAllChildren(code);
      if (!document.execCommand('copy')) return notify('선택된 내용을 직접 복사하세요');
      selection.removeAllRanges();
    }
    notify('복사됨');
  };
}

const tabs = [...document.querySelectorAll('[role=tab]')];
const preview = $('#zoom img');
tabs.forEach((tab, index) => {
  tab.onclick = () => {
    for (const item of tabs) {
      item.setAttribute('aria-selected', item === tab);
      item.tabIndex = item === tab ? 0 : -1;
    }
    $('#panel').setAttribute('aria-labelledby',tab.id);
    preview.src = './assets/' + tab.dataset.image + '.png';
    preview.alt = 'Bracket_01 ' + tab.textContent + ' 확대 보기';
  };
  tab.onkeydown = event => {
    const next = {ArrowLeft:index-1, ArrowRight:index+1, Home:0, End:tabs.length-1}[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const target = tabs[(next+tabs.length)%tabs.length];
    target.focus();
    target.click();
  };
});
const lightbox = $('#lightbox');
$('#zoom').onclick = () => {
  const img = $('#lightbox img');
  img.src = preview.src;
  img.alt = preview.alt;
  lightbox.showModal();
};
lightbox.onclick = event => {
  if (event.target !== $('#lightbox img')) lightbox.close();
};

const motion = $('#motion');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const mark = $('#mark').cloneNode(true);
mark.removeAttribute('id');
for (const path of mark.querySelectorAll('.frame,.ring')) path.setAttribute('pathLength', '1');
$('#motion svg').append(mark);
for (const button of document.querySelectorAll('[data-motion]')) {
  button.onclick = () => {
    if (reduced.matches) return notify('동작 줄이기 설정으로 모션을 생략했습니다');
    motion.showModal();
  };
}
motion.onanimationend = event => {
  if (event.target === motion) motion.close();
};
motion.onclick = () => motion.close();
reduced.onchange = () => motion.close();
document.addEventListener('visibilitychange', () => {
  if (document.hidden) motion.close();
});
