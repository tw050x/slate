// The windows on the page: each slide is a small script of commands, typed and answered as slate
// would. One clock drives the typing and the dot that fills up, so they always agree.

const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const TYPE = 62; // ms a letter, give or take
const ENTER = 420; // from the last letter to return
const LINE = 90; // between lines of output
const READ = 1300; // after a command's output
const LEAD_IN = 1300;
const LEAD_OUT = 1900;
const SWAP = 14; // ms a letter, when a name or the time changes

// Each pane is where it is, and each step is which pane, what is typed and what comes back. Output
// is lines of text, or of [text, colour] pieces.
const SLIDES = [
  {
    panes: [['~/lighthouse', 'fog']],
    steps: [
      [0, 'ls', [[['keeper.log  lamp.rs  map.txt  '], ['tides', 'blue']]]],
      [0, 'tail -3 keeper.log', ['02:14  lamp lit', '02:31  something in the fog', '02:32  it has a light too']],
      [0, 'git log --oneline -3', [
        [['c41f09e ', 'yellow'], ['(', 'yellow'], ['HEAD -> ', 'cyan'], ['fog', 'green'], [') ', 'yellow'], ['Keep the lamp on']],
        [['88d02ab ', 'yellow'], ['Count the blinks']],
        [['1e7730c ', 'yellow'], ['Nobody else is out here']],
      ]],
    ],
  },
  {
    layout: 'columns',
    panes: [['~/lighthouse', 'fog'], ['~/lighthouse', 'fog']],
    steps: [
      [0, 'git diff', [
        [['--- a/lamp.rs', 'bold']],
        [['+++ b/lamp.rs', 'bold']],
        [['@@ -7,3 +7,3 @@', 'cyan']],
        ' fn signal(lamp: &Lamp) {',
        [['-    lamp.blink(1);', 'red']],
        [['+    lamp.blink(3);', 'green']],
        ' }',
      ]],
      [1, 'cargo run', [
        [['    Finished', 'green'], [' in 0.41s']],
        [['     Running', 'green'], [' lighthouse']],
        'blink', 'blink', 'blink', [['waiting…', 'grey']],
      ]],
      [1, 'tail -1 keeper.log', ['03:07  it blinked back. three times']],
    ],
  },
  {
    layout: 'columns stacked',
    panes: [['~/lighthouse', 'fog'], ['~/lighthouse/tides', 'fog'], ['~/lighthouse', 'fog']],
    steps: [
      [0, 'cat map.txt', [
        [['  ~    ~      ~   ~', 'blue']],
        [['     ~     ~     ', 'blue'], ['?', 'yellow']],
        [['  ~     ~      ~', 'blue']],
        [['    /\\', 'grey'], ['    ~     ~', 'blue']],
        [['   /', 'grey'], ['▮', 'green'], [' \\__', 'grey'], ['   ~', 'blue']],
      ]],
      [1, 'cat tonight', ['low water  03:40']],
      [2, 'git commit -am "Go and see"', ['[fog 7c1d2e4] Go and see', ' 1 file changed, 1 insertion(+)']],
    ],
  },
];

const element = (tag, name, ...children) => {
  const node = document.createElement(tag);
  if (name) node.className = name;
  node.append(...children);
  return node;
};

// The visitor's time, worded as slate's own clock words it (in_words in src/info.rs).
function time() {
  const hours = ['twelve', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven'];
  const minutes = ['', 'five', 'ten', 'quarter', 'twenty', 'twenty-five', 'half'];
  const now = new Date();
  const minute = now.getMinutes();
  const here = hours[now.getHours() % 12];
  const next = hours[(now.getHours() + 1) % 12];
  const side = ['', 'just past ', 'just past ', 'nearly ', 'nearly '][minute % 5];
  const fives = Math.floor((minute + 2) / 5);
  if (fives === 0) return `${side}${here} o’clock`;
  if (fives <= 6) return `${side}${minutes[fives]} past ${here}`;
  if (fives <= 11) return `${side}${minutes[12 - fives]} to ${next}`;
  return `${side}${next} o’clock`;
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
  constructor({ layout = '', panes, steps }) {
    this.tab = element('span', 'tab');
    this.clock = element('span', 'clock', time());
    this.panes = panes.map(([folder, branch], i) => {
      const output = element('div', 'output');
      const typed = element('span');
      const input = element('div', 'input',
        element('p', '', `${folder}  `, element('span', 'red', branch)),
        element('p', '', '→ ', typed, element('span', 'cursor')));
      const stacked = layout.includes('stacked');
      const bottom = !(stacked && i === 1);
      input.classList.toggle('square-left', !bottom || i > 0);
      input.classList.toggle('square-right', !bottom || (panes.length > 1 && i === 0));
      return { folder, output, typed, node: element('div', 'pane', output, input) };
    });
    const lights = element('span', 'lights', element('i'), element('i'), element('i'));
    this.node = element('div', 'window',
      element('div', 'bar', lights, this.tab, this.clock),
      element('div', `panes ${layout}`, ...this.panes.map((pane) => pane.node)));
    this.plan(steps);
    this.reset();
  }

  // Work out in advance when everything happens, which also says how long the slide lasts.
  plan(steps) {
    this.events = [];
    let at = LEAD_IN;
    const then = (wait, run) => this.events.push([(at += wait), run]);
    for (const [index, command, lines] of steps) {
      const pane = this.panes[index];
      then(0, () => this.focus(pane));
      [...command].forEach((letter, i) => {
        const uneven = ((i * 37 + command.length * 11) % 50) - 20; // the same every time round
        then(TYPE + uneven + (letter === ' ' ? 40 : 0), () => pane.typed.append(letter));
      });
      then(ENTER, () => this.send(pane, command));
      for (const line of lines) then(LINE, () => pane.output.append(this.line(line)));
      at += READ;
    }
    this.length = at - READ + LEAD_OUT;
  }

  focus(pane) {
    for (const each of this.panes) each.node.classList.toggle('focus', each === pane);
  }

  send(pane, command) {
    const now = new Date().toLocaleTimeString('en-GB', { hour12: false });
    pane.typed.textContent = '';
    pane.output.append(element('div', 'sent',
      element('small', '', element('time', '', now), `  ${pane.folder}`), `→ ${command}`));
    change(this.tab, command);
  }

  line(line) {
    if (typeof line === 'string') return element('div', 'line', line);
    return element('div', 'line', ...line.map(([text, color]) => element('span', color, text)));
  }

  reset() {
    this.next = 0;
    clearInterval(this.tab.swap);
    this.tab.textContent = this.panes[0].folder.split('/').pop();
    for (const pane of this.panes) {
      pane.output.replaceChildren();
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
