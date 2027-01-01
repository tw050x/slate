// The windows on the page: each slide is a small script of commands, typed and answered as slate
// would. One clock drives the typing and the dot that fills up, so they always agree.

import { inWords, pick } from './words.js';

const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const TYPE = 62; // ms a letter, give or take
const ENTER = 420; // from the last letter to return
const LINE = 90; // between lines of output
const READ = 1300; // after a command's output
const LEAD_IN = 1300;
const LEAD_OUT = 1900;
const SWAP = 14; // ms a letter, when a name or the time changes

// Agents that a tab says are running in it, by the command that starts them, as in src/theme.rs.
const AGENTS = {
  claude: ['Claude', '#d97757'],
  codex: ['Codex', '#dfe2e6'],
  gemini: ['Gemini', '#7baaf7'],
  opencode: ['OpenCode', '#fab283'],
  aider: ['Aider', '#4ade80'],
};

// A radio signal: static, then what it says, a letter at a time.
const BARS = '▁▂▃▄▅▆▇█';
const signal = Array.from({ length: 22 }, (_, t) => [[
  Array.from({ length: 20 }, (_, x) => {
    const wave = Math.sin(x * 0.9 + t * 0.8) * Math.sin(x * 0.23 - t * 0.5) + Math.sin(x * 2.7 + t * 1.9) * 0.35;
    return BARS[Math.min(7, Math.floor(Math.abs(wave) * 7))];
  }).join(''), 'cyan']]);
const MESSAGE = 'i see your light';
const decoded = [...MESSAGE].map((_, i) => [['> ', 'grey'], [MESSAGE.slice(0, i + 1), 'yellow'], ['▒'.repeat(MESSAGE.length - i - 1), 'grey']]);

// A sonar screen: each time the beam comes round, whatever is out there has come closer.
const TURN = 14;
const sonar = Array.from({ length: TURN * 5 }, (_, t) => {
  const beam = (t / TURN) * 2 * Math.PI;
  const turn = Math.floor((t + TURN - 11) / TURN);
  const [blipX, blipY] = [[7, -4], [6, -3], [4, -2], [3, -2], [2, -1], [1, 0]][turn];
  const rows = [];
  for (let y = -4; y <= 4; y++) {
    const row = [];
    for (let x = -9; x <= 9; x++) {
      const distance = Math.hypot(x / 2, y);
      const behind = (beam - Math.atan2(y, x / 2) + 4 * Math.PI) % (2 * Math.PI);
      if (x === 0 && y === 0) row.push(['▮', 'green']);
      else if (x === blipX && y === blipY) row.push(['●', 'yellow']);
      else if (distance > 4.3) row.push([' ', '']);
      else if (behind < 0.45) row.push(['•', 'green']);
      else row.push(['·', behind < 1.3 ? 'green' : 'grey']);
    }
    rows.push(row, [['\n', '']]);
  }
  return rows.slice(0, -1).flat();
});

// Each pane is where it is, and each step is which pane, what is typed and what comes back. Output
// is lines of text, or of [text, colour] pieces. `frames` are shown one after another in the same
// place, and `after` waits before a line. Something left `running` doesn't hold up the next step.
// `tabs` are the ones in the background.
const SLIDES = [
  {
    tabs: ['codex', 'gemini'],
    panes: [['~/lighthouse', 'fog']],
    steps: [
      [0, 'git blame lamp.rs', [
        [['3f1c09e ', 'yellow'], ['(you     2026) ', 'grey'], ['lamp.light();']],
        [['88d02ab ', 'yellow'], ['(you     2026) ', 'grey'], ['lamp.turn();']],
        [['0000000 ', 'red'], ['(nobody  1899) ', 'grey'], ['lamp.answer();']],
      ]],
      [0, 'radio --tune 2182kHz | morse --decode', [{ frames: signal, every: 90 }, { frames: decoded, every: 95 }]],
      [0, 'claude -p "who wrote line 3?"', [
        { after: 1100, line: [['⏺ ', 'green'], ['Nobody did. It was there before the file was.']] },
        { after: 700, line: [['⏺ ', 'green'], ['I would leave the lamp on.']] },
      ]],
    ],
  },
  {
    layout: 'columns',
    tabs: ['opencode', 'aider'],
    panes: [['~/lighthouse', 'fog'], ['~', '']],
    steps: [
      [0, 'sonar --watch', [{ frames: sonar, every: 200 }], 'running'],
      [1, 'ssh the-other-light', [
        { after: 500, line: 'The host key is not known.' },
        [['SHA256:', 'grey'], ['it+is+the+same+as+yours', 'yellow']],
        { after: 900, line: [['Connected.', 'green']] },
      ]],
      [1, 'who', [
        'you   tty1   tonight',
        [['you   tty2   1899', 'red']],
      ]],
      [1, 'codex exec "who is on tty2?"', [
        { after: 1000, line: [['• ', 'grey'], ['You are.']] },
        { after: 700, line: [['• ', 'grey'], ['You have been for 127 years.']] },
      ]],
    ],
  },
];

const element = (tag, name, ...children) => {
  const node = document.createElement(tag);
  if (name) node.className = name;
  node.append(...children);
  return node;
};

const language = pick(navigator.languages);
function time() {
  const now = new Date();
  return inWords(language, now.getHours(), now.getMinutes());
}

// Change a text one letter at a time, in a random order, as src/swap.rs does.
function change(node, to, right) {
  clearInterval(node.swap);
  if (still) return void (node.textContent = to);
  const length = Math.max(node.textContent.length, to.length);
  const pad = (text) => [...(right ? text.padStart(length) : text.padEnd(length))];
  const letters = pad(node.textContent);
  const target = pad(to);
  const left = letters.map((_, i) => i).filter((i) => letters[i] !== target[i]);
  node.swap = setInterval(() => {
    const [i] = left.splice(Math.floor(Math.random() * left.length), 1);
    if (i !== undefined) letters[i] = target[i];
    node.textContent = left.length ? letters.join('') : to;
    if (!left.length) clearInterval(node.swap);
  }, SWAP);
}

class Slide {
  constructor({ layout = '', tabs, panes, steps }) {
    this.tab = element('span', 'name');
    this.pill = element('span', 'pill');
    const others = tabs.map((agent) => {
      const pill = element('span', 'pill');
      this.name(pill, agent);
      return element('span', 'tab other', element('span', 'name', agent), pill);
    });
    this.clock = element('span', 'clock', time());
    this.panes = panes.map(([folder, branch]) => {
      const output = element('div', 'output');
      const typed = element('span');
      const input = element('div', 'input',
        element('p', '', `${folder}  `, element('span', 'red', branch)),
        element('p', '', '→ ', typed, element('span', 'cursor')));
      return { folder, output, typed, node: element('div', 'pane', output, input) };
    });
    const lights = element('span', 'lights', element('i'), element('i'), element('i'));
    this.node = element('div', 'window',
      element('div', 'bar', lights, element('span', 'tab', this.tab, this.pill), ...others, this.clock),
      element('div', `panes ${layout}`, ...this.panes.map((pane) => pane.node)));
    this.plan(steps);
    this.reset();
  }

  // Work out in advance when everything happens, which also says how long the slide lasts.
  plan(steps) {
    this.events = [];
    let at = LEAD_IN;
    let end = 0;
    const then = (wait, run) => this.events.push([(at += wait), run]);
    for (const [index, command, lines, running] of steps) {
      const pane = this.panes[index];
      then(0, () => this.focus(pane));
      [...command].forEach((letter, i) => {
        const uneven = ((i * 37 + command.length * 11) % 50) - 20; // the same every time round
        then(TYPE + uneven + (letter === ' ' ? 40 : 0), () => pane.typed.append(letter));
      });
      then(ENTER, () => this.send(pane, command, running));
      const sent = at;
      for (const line of lines) {
        if (line.frames) {
          const place = this.line('');
          then(LINE, () => pane.output.append(place));
          for (const frame of line.frames) then(line.every, () => place.replaceChildren(...this.line(frame).childNodes));
        } else {
          then(line.after ?? LINE, () => pane.output.append(this.line(line.line ?? line)));
        }
      }
      // An agent that has answered is gone again by the time the next thing is typed.
      if (AGENTS[command.split(' ')[0]]) then(LINE * 4, () => this.name(this.pill));
      end = Math.max(end, at);
      if (running) at = sent;
      at += READ;
    }
    this.events.sort(([a], [b]) => a - b);
    this.length = end + LEAD_OUT;
  }

  focus(pane) {
    for (const each of this.panes) each.node.classList.toggle('focus', each === pane);
  }

  send(pane, command, running) {
    const now = new Date().toLocaleTimeString('en-GB', { hour12: false });
    pane.typed.textContent = '';
    pane.node.classList.toggle('running', Boolean(running));
    pane.output.append(element('div', 'sent',
      element('small', '', element('time', '', now), `  ${pane.folder}`), `→ ${command}`));
    change(this.tab, command);
    this.name(this.pill, command.split(' ')[0]);
  }

  // Show an agent in a tab's pill, or nothing for any other command.
  name(pill, command) {
    const [label, color] = AGENTS[command] ?? ['', ''];
    pill.textContent = label;
    pill.style.background = color;
  }

  line(line) {
    if (typeof line === 'string') return element('div', 'line', line);
    return element('div', 'line', ...line.map(([text, color]) => element('span', color, text)));
  }

  reset() {
    this.next = 0;
    clearInterval(this.tab.swap);
    this.tab.textContent = this.panes[0].folder.split('/').pop();
    this.name(this.pill);
    for (const pane of this.panes) {
      pane.output.replaceChildren();
      pane.node.classList.remove('running');
      pane.typed.textContent = '';
    }
    this.focus(this.panes[0]);
  }

  // Catch up with everything due by `elapsed`.
  run(elapsed) {
    while (this.next < this.events.length && this.events[this.next][0] <= elapsed) this.events[this.next++][1]();
  }
}

const slides = SLIDES.map((slide) => new Slide(slide));
document.getElementById('stage').append(...slides.map((slide) => slide.node));
const dots = slides.map((_, i) => {
  const fill = element('i');
  const button = element('button', '', element('span', '', fill));
  button.type = 'button';
  button.ariaLabel = `Slide ${i + 1} of ${slides.length}`;
  button.addEventListener('click', () => show(i));
  return { button, fill };
});
document.getElementById('dots').append(...dots.map((dot) => dot.button));

let current = -1;
let elapsed = 0;

function show(index) {
  const slide = slides[index];
  if (index !== current) {
    slides[current]?.node.classList.replace('on', 'gone');
    slide.node.classList.remove('gone'); // back to waiting on the right, at once
    slide.node.getBoundingClientRect();
    slide.node.classList.add('on');
  }
  current = index;
  elapsed = 0;
  slide.reset();
  dots.forEach(({ button, fill }, i) => {
    button.toggleAttribute('aria-current', i === index);
    fill.style.transform = '';
  });
  if (still) {
    slide.run(Infinity);
    dots[index].fill.style.transform = 'none';
  }
}

// Frames stop while the page is hidden, and the slide waits with them.
let last;
function frame(now) {
  elapsed += Math.min(now - (last ?? now), 100);
  last = now;
  const slide = slides[current];
  slide.run(elapsed);
  dots[current].fill.style.transform = `translateX(${Math.min(elapsed / slide.length, 1) * 100 - 100}%)`;
  if (elapsed >= slide.length) show((current + 1) % slides.length);
  requestAnimationFrame(frame);
}

show(0);
if (!still) requestAnimationFrame(frame);

let clock = time();
setInterval(() => {
  if (clock === time()) return;
  clock = time();
  for (const slide of slides) change(slide.clock, clock, true);
}, 1000);
