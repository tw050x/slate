// The window on the page: one strip of columns, where everything happens at the same time and the
// window slides to where you are needed. One clock drives it all, and the dots that fill up, so
// they always agree.

import { inWords, mistakes, pick } from './words.js';

const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const TYPE = 62; // ms a letter, give or take
const ENTER = 420; // from the last letter to return
const LINE = 90; // between lines of output
const READ = 1300; // after a command's output
const LEAD_IN = 1300;
const LEAD_OUT = 2600;
const ARRIVE = 900; // from starting to slide to starting to type
const FADE = 450; // at the very end
// When the time changes, as in src/rain.rs: code starts to fall within SPREAD, takes FALL a row from
// ROWS above the time to ROWS below, and fades over TRAIL. Letters it hits scramble for a while.
const [SPREAD, SCRAMBLE, FALL, TRAIL, FLICKER, ROWS] = [250, 380, 80, 620, 70, 2];
const CODE = [...'ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾅﾆﾇﾈﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾗﾘﾙﾚﾛﾜﾝ012345789:=*+<>'];
const NOTICEABLE = 500; // how long work has to take before the overview shows it, as in src/activity.rs

// What each agent's column pulses in, as in src/theme.rs, and the prompt it has of its own.
const AGENTS = {
  claude: { color: '#d97757', prompt: '❯ ' },
  codex: { color: '#dfe2e6', prompt: '› ' },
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
const SWEEP = 200; // ms a step
function sonar(step, steps) {
  const beam = (step / TURN) * 2 * Math.PI;
  const near = Math.floor((step + TURN - 11) / TURN) / Math.floor((steps + TURN - 11) / TURN);
  const [blipX, blipY] = [Math.round(7 - 6 * near), Math.round(-4 + 4 * near)];
  const rows = [];
  for (let y = -4; y <= 4; y++) {
    for (let x = -9; x <= 9; x++) {
      const distance = Math.hypot(x / 2, y);
      const behind = (beam - Math.atan2(y, x / 2) + 40 * Math.PI) % (2 * Math.PI);
      if (x === 0 && y === 0) rows.push(['▮', 'green']);
      else if (x === blipX && y === blipY) rows.push(['●', 'yellow']);
      else if (distance > 4.3) rows.push([' ', '']);
      else if (behind < 0.45) rows.push(['•', 'green']);
      else rows.push(['·', behind < 1.3 ? 'green' : 'grey']);
    }
    rows.push(['\n', '']);
  }
  return rows.slice(0, -1);
}

// Folder and branch of each column.
const [LAMP, SONAR, FAR] = [0, 1, 2];
const COLUMNS = [['~/lighthouse', 'fog'], ['~/lighthouse', 'fog'], ['~', '']];

// Each stop is the column to slide to, and what is typed there and comes back. Output is lines of
// text, or of [text, colour] pieces. `frames` are shown one after another in the same place, and
// `after` waits before a line. Agents think for a while first, and with `leave` you don't wait for
// them. `ask` is typed to the agent that is already there.
const STOPS = [
  {
    column: LAMP,
    steps: [
      { type: 'git blame lamp.rs', lines: [
        [['3f1c09e ', 'yellow'], ['(you     2026) ', 'grey'], ['lamp.light();']],
        [['88d02ab ', 'yellow'], ['(you     2026) ', 'grey'], ['lamp.turn();']],
        [['0000000 ', 'red'], ['(nobody  1899) ', 'grey'], ['lamp.answer();']],
      ] },
      { type: 'radio --tune 2182kHz | morse --decode', lines: [{ frames: signal, every: 90 }, { frames: decoded, every: 95 }] },
      { type: 'claude "who wrote line 3?"', think: 8200, leave: true, lines: [
        [['⏺ ', 'green'], ['Nobody did. It was there before the file was.']],
      ] },
    ],
  },
  {
    column: FAR,
    steps: [
      { type: 'ssh the-other-light', lines: [
        { after: 500, line: 'The host key is not known.' },
        [['SHA256:', 'grey'], ['it+is+the+same+as+yours', 'yellow']],
        { after: 900, line: [['Connected.', 'green']] },
      ] },
      { type: 'who', lines: [
        'you   tty1   tonight',
        [['you   tty2   1899', 'red']],
      ] },
      { type: 'codex "who is on tty2?"', think: 2400, lines: [
        [['• ', 'grey'], ['You are.']],
        { after: 900, line: [['• ', 'grey'], ['You have been for 127 years.']] },
      ] },
    ],
  },
  {
    column: LAMP,
    steps: [
      { ask: 'should i turn the lamp off?', think: 2600, lines: [
        [['⏺ ', 'green'], ['I would leave it on.']],
        { after: 1000, line: [['⏺ ', 'green'], ['Something is steering by it.']] },
      ] },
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

function line(content) {
  if (typeof content === 'string') return element('div', 'line', content);
  return element('div', 'line', ...content.map(([text, color]) => element('span', color, text)));
}

// One column: a shell, or the agent that is running in it.
class Column {
  constructor([folder, branch]) {
    this.folder = folder;
    this.output = element('div', 'output');
    this.typed = element('span');
    this.asked = element('span');
    this.prompt = element('span');
    const input = element('div', 'input',
      element('p', '', `${folder}  `, element('span', 'red', branch)),
      element('p', '', '→ ', this.typed, element('span', 'cursor')));
    const agent = element('div', 'ask', this.prompt, this.asked, element('span', 'cursor'));
    this.node = element('div', 'pane', this.output, input, agent);
    this.bar = element('i');
  }

  reset() {
    this.output.replaceChildren();
    this.typed.textContent = '';
    this.asked.textContent = '';
    this.node.classList.remove('running', 'agent', 'focus');
    this.bar.className = '';
  }

  focus(focused) {
    this.node.classList.toggle('focus', focused);
    this.bar.classList.toggle('focus', focused);
    if (focused) this.bar.classList.remove('finished');
  }

  send(command) {
    const now = new Date().toLocaleTimeString('en-GB', { hour12: false });
    const agent = AGENTS[command.split(' ')[0]];
    this.typed.textContent = '';
    this.node.classList.add('running');
    this.node.classList.toggle('agent', Boolean(agent));
    this.prompt.textContent = agent?.prompt ?? '';
    this.bar.style.setProperty('--working', agent?.color ?? 'var(--blue)');
    this.output.append(element('div', 'sent',
      element('small', '', element('time', '', now), `  ${this.folder}`), `→ ${command}`));
  }

  ask(question) {
    this.asked.textContent = '';
    this.output.append(element('div', 'asked', this.prompt.textContent, question));
  }

  work() {
    this.bar.classList.add('working');
  }

  // Green until you have been to look.
  finish() {
    const unseen = this.bar.classList.contains('working') && !this.bar.classList.contains('focus');
    this.bar.classList.remove('working');
    this.bar.classList.toggle('finished', unseen);
    if (!this.node.classList.contains('agent')) this.node.classList.remove('running');
  }
}

const columns = COLUMNS.map((column) => new Column(column));
const clock = element('span', 'clock', time());
const rain = element('div', 'rain');
const strip = element('div', 'strip', ...columns.map((column) => column.node));
const overview = element('div', 'overview', ...columns.map((column) => column.bar));
const lights = element('span', 'lights', element('i'), element('i'), element('i'));
document.getElementById('stage').append(
  element('div', 'window', element('div', 'bar', lights, clock), rain, overview, element('div', 'panes', strip)));

// Slide no further than it takes to see all of a column, as the app does.
let shown = columns[LAMP];
let scroll = 0;
function reveal(column) {
  shown = column;
  const [whole, width] = [strip.scrollWidth, strip.clientWidth];
  const { offsetLeft: left, offsetWidth } = column.node;
  scroll = Math.max(0, Math.min(Math.max(scroll, left + offsetWidth - width), left, whole - width));
  strip.style.transform = `translateX(${-scroll}px)`;
  columns.forEach(({ node, bar }) => (bar.style.flexGrow = node.offsetWidth));
}

// Work out in advance when everything happens, which also says how long each stop lasts.
const events = [];
const stops = [];
let at = 0;
const when = (time, run) => events.push([time, run]);
const then = (wait, run) => when((at += wait), run);

function type(text, place) {
  [...text].forEach((letter, i) => {
    const uneven = ((i * 37 + text.length * 11) % 50) - 20; // the same every time round
    then(TYPE + uneven + (letter === ' ' ? 40 : 0), () => place.append(letter));
  });
}

function think(column, ms) {
  const place = element('div', 'line grey');
  then(LINE, () => column.output.append(place));
  for (let t = 0; t < ms; t += 120) {
    when(at + t, () => (place.textContent = `${'·✢✳✶✻✽✻✶✳✢'[(t / 120) % 10]} Listening… ${Math.floor(t / 1000)}s`));
  }
  then(ms, () => place.remove());
}

for (const { column: index, steps } of STOPS) {
  const column = columns[index];
  const start = at;
  then(0, () => {
    columns.forEach((each) => each.focus(each === column));
    reveal(column);
  });
  at += start ? ARRIVE : LEAD_IN;
  for (const step of steps) {
    type(step.type ?? step.ask, step.ask ? column.asked : column.typed);
    then(ENTER, () => (step.ask ? column.ask(step.ask) : column.send(step.type)));
    const sent = at;
    if (step.think) think(column, step.think);
    for (const each of step.lines) {
      if (each.frames) {
        const place = line('');
        then(LINE, () => column.output.append(place));
        for (const frame of each.frames) then(each.every, () => place.replaceChildren(...line(frame).childNodes));
      } else {
        then(each.after ?? LINE, () => column.output.append(line(each.line ?? each)));
      }
    }
    then(LINE, () => column.finish());
    if (at - sent > NOTICEABLE) when(sent + NOTICEABLE, () => column.work());
    if (step.leave) at = sent;
    at += READ;
  }
  stops.push({ start, end: at });
}
const length = (stops.at(-1).end += LEAD_OUT);
when(length - FADE, () => strip.classList.add('over'));

// The sonar was there before you came, and goes on all the while.
const screen = line('');
when(0, () => {
  columns[SONAR].send('sonar --watch');
  columns[SONAR].output.append(screen);
  columns[SONAR].work();
});
const sweeps = Math.floor(length / SWEEP);
for (let i = 0; i < sweeps; i++) when(i * SWEEP, () => screen.replaceChildren(...line(sonar(i, sweeps)).childNodes));
events.sort(([a], [b]) => a - b);

let next = 0;
let elapsed = 0;

// Catch up with everything due by now.
function run() {
  while (next < events.length && events[next][0] <= elapsed) events[next++][1]();
}

function restart() {
  next = 0;
  strip.classList.remove('over');
  columns.forEach((column) => column.reset());
}

const dots = stops.map((stop, i) => {
  const fill = element('i');
  const button = element('button', '', element('span', '', fill));
  button.type = 'button';
  button.ariaLabel = `Part ${i + 1} of ${stops.length}`;
  button.addEventListener('click', () => {
    restart();
    // Without motion, each part shows how it ends.
    elapsed = still ? stop.end - FADE - 1 : stop.start;
    run();
    progress();
  });
  return { button, fill, ...stop };
});
document.getElementById('dots').append(...dots.map((dot) => dot.button));

function progress() {
  for (const { button, fill, start, end } of dots) {
    const on = elapsed >= start && elapsed < end;
    button.toggleAttribute('aria-current', on);
    fill.style.transform = on ? `translateX(${still ? 0 : ((elapsed - start) / (end - start)) * 100 - 100}%)` : '';
  }
}

// Frames stop while the page is hidden, and everything waits with them.
let last;
function frame(now) {
  elapsed += Math.min(now - (last ?? now), 100);
  last = now;
  if (elapsed >= length) {
    elapsed = 0;
    restart();
  }
  run();
  progress();
  requestAnimationFrame(frame);
}

new ResizeObserver(() => {
  strip.classList.add('resizing');
  reveal(shown);
  strip.getBoundingClientRect();
  strip.classList.remove('resizing');
}).observe(strip);
if (still) dots[0].button.click();
else requestAnimationFrame(frame);

// Change the time into the next one while code rains through it from above: through all of it, or
// only the letters that differ.
function change(to, all = true) {
  clearInterval(clock.timer);
  rain.replaceChildren();
  const from = clock.textContent;
  clock.textContent = to;
  if (still) return;
  const length = Math.max(from.length, to.length);
  const [old, target] = [[...from.padStart(length)], [...to.padStart(length)]];
  const any = () => CODE[Math.floor(Math.random() * CODE.length)];
  const begin = old.map((letter, i) => (letter === target[i] && !all ? Infinity : Math.random() * SPREAD));
  const drops = begin.flatMap((at, i) => (at === Infinity ? [] : [-2, -1, 1, 2].map((row) => {
    const drop = element('span', '', any());
    drop.style.cssText = `right: ${length - 1 - i}ch; top: ${row * 9.5}px; animation: fall ${TRAIL}ms linear ${at + (row + ROWS) * FALL}ms both`;
    return drop;
  })));
  rain.append(...drops);
  const hit = begin.map((at) => at + ROWS * FALL);
  const start = performance.now();
  clock.timer = setInterval(() => {
    const now = performance.now() - start;
    for (const drop of drops) drop.textContent = any();
    clock.replaceChildren(...target.map((letter, i) => {
      if (hit[i] === Infinity || now >= hit[i] + SCRAMBLE) return letter;
      return now < hit[i] ? old[i] : element('b', '', any());
    }));
    if (now < SPREAD + 2 * ROWS * FALL + TRAIL) return;
    clearInterval(clock.timer);
    rain.replaceChildren();
    clock.textContent = to;
  }, FLICKER);
}

let said = time();
setInterval(() => {
  if (said === time()) return;
  said = time();
  clearTimeout(clock.error);
  change(said);
  later();
}, 1000);

// Now and then a letter is wrong, and put right a moment later, as in src/clock.rs.
const later = () => (clock.error = setTimeout(mistake, 8000 + Math.random() * 17000));

function mistake() {
  if (still || document.hidden) return later();
  const wrong = mistakes(language, said);
  change(wrong[Math.floor(Math.random() * wrong.length)], false);
  clock.error = setTimeout(() => {
    change(said, false);
    later();
  }, 2400);
}
later();
