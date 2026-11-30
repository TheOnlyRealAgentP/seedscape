// Minecraft-flavoured UI: Seedscape's own pixel-art icons and procedurally generated block-like
// textures (random noise in dirt / stone / deepslate tones — no game assets), set as CSS variables.

const PAL = {
  '.': null, k: '#1b1b1b', w: '#f4f4f4', g: '#5d9e3a', G: '#3f7a26', d: '#79553a', D: '#5a3d28', s: '#9a9a9a', S: '#6b6b6b',
  r: '#d23b2f', R: '#8c1f18', y: '#f2c84b', Y: '#b58a1e', b: '#4c7fd6', B: '#2c4f99', p: '#7a4e2a', P: '#4f3018', o: '#e07b2e',
  l: '#cfe8ff', e: '#2d2d2d', t: '#c9a56b', T: '#9c7a46', c: '#5ad0c8',
};

// 12x12 drawings
const ICONS = {
  biomes: [
    '............',
    '.gggggggggg.',
    '.gGgggGgggg.',
    '.ggggggggGg.',
    '.dGdgdGdgdd.',
    '.ddddddDddd.',
    '.dDdddddddd.',
    '.ddddDddddd.',
    '.dddddddDdd.',
    '.dDdddddddd.',
    '.ddddddDddd.',
    '............',
  ],
  structures: [
    '.....RR.....',
    '....RrrR....',
    '...RrrrrR...',
    '..RrrrrrrR..',
    '.RrrrrrrrrR.',
    '..tttttttt..',
    '..tbbtTttt..',
    '..tbbtTttt..',
    '..ttttPPtt..',
    '..ttttPPtt..',
    '..ttttPPtt..',
    '..SSSSSSSS..',
  ],
  find: [
    '....SSSS....',
    '...SllllS...',
    '..SllwlllS..',
    '..SlwlllllS.',
    '..SlllllllS.',
    '..SlllllllS.',
    '...SllllS...',
    '....SSSSpp..',
    '........ppp.',
    '.........ppp',
    '..........pp',
    '............',
  ],
  pins: [
    '..P.........',
    '..Prrrrr....',
    '..Prrrrrrr..',
    '..Prrrrrrrr.',
    '..PrrrrrrR..',
    '..PrrrrR....',
    '..P.........',
    '..P.........',
    '..P.........',
    '..P.........',
    '.PPP........',
    '............',
  ],
  display: [
    '............',
    '.....yy.....',
    '...yyyyyy...',
    '.yyyywwyyyy.',
    'yyyywwwbbyyy',
    'yyyywwbBbyyy',
    'yyyywbbBbyyy',
    '.yyyybbbyyy.',
    '...yyyyyy...',
    '.....yy.....',
    '............',
    '............',
  ],
  goto: [
    '....SSSS....',
    '..SSyyyySS..',
    '.SyyyrryyyS.',
    '.SyyyrryyyS.',
    'SyyyyrryyyyS',
    'SyyyykkyyyyS',
    'SyyyyeeyyyyS',
    'SyyyyeeyyyyS',
    '.SyyyeeyyyS.',
    '.SyyyyyyyyS.',
    '..SSyyyySS..',
    '....SSSS....',
  ],
  finder: [
    '............',
    '....gg.gg...',
    '...gGgggGg..',
    '....gg.gg...',
    '......G.....',
    '......G.....',
    '.....G......',
    '..dddddddd..',
    '.dDddddDddd.',
    '.ddddDddddd.',
    '..dddddddd..',
    '............',
  ],
  sandbox: [
    '.........oo.',
    '........oyyo',
    '.......oyyo.',
    '......tyyo..',
    '.....tyyt...',
    '....tyyt....',
    '...tyyt.....',
    '..tyyt......',
    '..TTt.......',
    '..ek........',
    '............',
    '............',
  ],
  about: [
    '............',
    '.pppppppppp.',
    '.pwwwwwwwwP.',
    '.pwkkkkkkwP.',
    '.pwwwwwwwwP.',
    '.pwkkkkwwwP.',
    '.pwwwwwwwwP.',
    '.pwkkkkkkwP.',
    '.pwwwwwwwwP.',
    '.ppppppppPP.',
    '..rr........',
    '..r.........',
  ],
  camera: [
    '............',
    '....wwww....',
    '.wwwwwwwwww.',
    '.w........w.',
    '.w..wwww..w.',
    '.w.w....w.w.',
    '.w.w....w.w.',
    '.w..wwww..w.',
    '.w........w.',
    '.wwwwwwwwww.',
    '............',
    '............',
  ],
  full: [
    'wwww....wwww',
    'w..........w',
    'w..........w',
    'w..........w',
    '............',
    '............',
    '............',
    '............',
    'w..........w',
    'w..........w',
    'w..........w',
    'wwww....wwww',
  ],
  reset: [
    '............',
    '...wwwww....',
    '..w.....w...',
    '.w.......w..',
    '.w.....wwwww',
    '.w......www.',
    '.w.......w..',
    '.w..........',
    '..w.....w...',
    '...wwwww....',
    '............',
    '............',
  ],
};

function drawIcon(rows, scale) {
  const c = document.createElement('canvas'); c.width = 12 * scale; c.height = 12 * scale;
  const x = c.getContext('2d');
  rows.forEach((row, j) => [...row].forEach((ch, i) => { const col = PAL[ch]; if (col) { x.fillStyle = col; x.fillRect(i * scale, j * scale, scale, scale); } }));
  return c.toDataURL();
}

function noiseTile(colors, weights, seed, darken = 0) {
  const c = document.createElement('canvas'); c.width = c.height = 16;
  const x = c.getContext('2d');
  let s = seed >>> 0 || 1;
  const rnd = () => (s = Math.imul(s ^ (s >>> 15), 0x2c1b3c6d) ^ Math.imul(s ^ (s >>> 13), 0x297a2d39), ((s >>> 0) % 10000) / 10000);
  const total = weights.reduce((a, b) => a + b, 0);
  for (let j = 0; j < 16; j++) for (let i = 0; i < 16; i++) {
    let r = rnd() * total, k = 0;
    while (r > weights[k]) { r -= weights[k]; k++; }
    x.fillStyle = colors[Math.min(k, colors.length - 1)]; x.fillRect(i, j, 1, 1);
  }
  if (darken) { x.fillStyle = `rgba(0,0,0,${darken})`; x.fillRect(0, 0, 16, 16); }
  return c.toDataURL();
}

/** Set the textures as CSS variables and put the icons on the rail and logo. */
export function applyTheme() {
  const root = document.documentElement.style;
  root.setProperty('--tx-dirt', `url(${noiseTile(['#6b4a30', '#59402a', '#7a5638', '#4b3422', '#866042'], [5, 4, 3, 2, 1], 7, 0.62)})`);
  root.setProperty('--tx-stone', `url(${noiseTile(['#7f7f7f', '#747474', '#8a8a8a', '#6a6a6a'], [6, 4, 3, 2], 11)})`);
  root.setProperty('--tx-stone-dark', `url(${noiseTile(['#4b4b4b', '#444444', '#525252', '#3c3c3c'], [6, 4, 3, 2], 13)})`);
  root.setProperty('--tx-deep', `url(${noiseTile(['#2f2f35', '#29292e', '#35353b', '#232327', '#3b3b42'], [6, 4, 3, 2, 1], 23)})`);
  for (const b of document.querySelectorAll('[data-ico]')) {
    const rows = ICONS[b.dataset.ico]; if (!rows) continue;
    const img = new Image(); img.src = drawIcon(rows, 2); img.alt = ''; img.className = 'px-ico';
    b.prepend(img);
  }
  const logo = document.getElementById('brandLogo');
  if (logo) logo.style.backgroundImage = `url(${drawIcon(ICONS.biomes, 3)})`;
}

export function iconURL(name, scale = 2) { return ICONS[name] ? drawIcon(ICONS[name], scale) : ''; }
