/** All sound is synthesized: a small step sequencer whose filter opens as color returns, and one-shot effects. */
type Wave = 'pulse' | 'square' | 'triangle' | 'sine' | 'sawtooth';
interface Song {
  bpm: number;
  chords: number[][];
  bass: string;
  lead: string[];
  arp: number[];
  kick: string;
  snare: string;
  hat: string;
}

const NOTE: Record<string, number> = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
/** "E5" or "G#4" as a MIDI number. */
const midi = (name: string) => NOTE[name[0]] + (name[1] === '#' ? 1 : 0) + (Number(name.at(-1)) + 1) * 12;
const hertz = (note: number) => 440 * 2 ** ((note - 69) / 12);

const C = [48, 60, 64, 67, 72];
const G = [43, 59, 62, 67, 71];
const Am = [45, 60, 64, 69, 72];
const F = [41, 57, 60, 65, 69];
const Em = [40, 59, 64, 67, 71];
const E = [40, 56, 59, 64, 68];
const Dm = [38, 57, 62, 65, 69];
const FIELD: Song = {
  bpm: 126,
  chords: [C, G, Am, F, C, G, F, G, Am, Em, F, C, Am, Em, F, G],
  bass: 'x..x..x.x..x.xx.',
  arp: [1, 2, 3, 4, 3, 2, 4, 3],
  lead: [
    'E5 - G5 - C6 - B5 G5',
    'D5 - G5 - B5 - A5 G5',
    'C5 - E5 - A5 - G5 E5',
    'F5 - A5 - G5 F5 E5 D5',
    'E5 - G5 - C6 - D6 E6',
    'D6 - B5 - G5 - A5 B5',
    'C6 - A5 - F5 - G5 A5',
    'B5 - - G5 D5 - - .',
    'A5 - - C6 - B5 A5 -',
    'G5 - - B5 - A5 G5 E5',
    'F5 - - A5 - G5 F5 -',
    'E5 - G5 - E5 - . .',
    'A5 - - C6 - D6 E6 -',
    'D6 - B5 - G5 - E5 -',
    'F5 - A5 - C6 - A5 -',
    'B5 - D6 - G6 - - .',
  ],
  kick: 'x...x...x...x.x.',
  snare: '....x.......x...',
  hat: 'x.xxx.x.x.xxx.xx',
};
const BOSS: Song = {
  bpm: 152,
  chords: [Am, Am, F, E, Am, Am, Dm, E],
  bass: 'x.xxx.xxx.xxx.xx',
  arp: [1, 4, 2, 3, 1, 4, 3, 2],
  lead: [
    'A5 - . A5 C6 - B5 -',
    'A5 - E5 - . E5 G5 G#5',
    'A5 - . A5 C6 - D6 -',
    'B5 - G#5 - E5 - - .',
    'E6 - . E6 D6 - C6 -',
    'B5 - C6 - A5 - . .',
    'D6 - F6 - E6 - D6 -',
    'B5 - G#5 - B5 - E6 -',
  ],
  kick: 'x..xx...x..xx...',
  snare: '....x.......x..x',
  hat: 'xxxxxxxxxxxxxxxx',
};

export class Audio {
  private context: AudioContext | null = null;
  private master!: GainNode;
  private music!: GainNode;
  private filter!: BiquadFilterNode;
  private effects!: GainNode;
  private echo!: DelayNode;
  private sides!: [StereoPannerNode, StereoPannerNode];
  private noiseBuffer!: AudioBuffer;
  private pulse!: PeriodicWave;
  private song: Song | null = null;
  private step = 0;
  private nextTime = 0;
  private timer = 0;
  private color = 0;
  private combo = 0;
  private comboAt = 0;
  muted = localStorage.getItem('paint-it-back.muted') === '1';

  /** Browsers only allow sound after a click or key press. */
  unlock(): void {
    if (this.context) {
      void this.context.resume();
      return;
    }
    const Context = window.AudioContext;
    if (!Context) return;
    const context = (this.context = new Context());
    const now = context.currentTime;
    const limiter = context.createDynamicsCompressor();
    limiter.threshold.value = -14;
    limiter.ratio.value = 6;
    limiter.connect(context.destination);
    this.master = context.createGain();
    this.master.gain.setValueAtTime(this.muted ? 0 : 0.8, now);
    this.master.connect(limiter);
    this.filter = context.createBiquadFilter();
    this.filter.type = 'lowpass';
    this.filter.frequency.value = 700;
    this.filter.Q.value = 0.8;
    this.filter.connect(this.master);
    this.music = context.createGain();
    this.music.gain.value = 0.85;
    this.music.connect(this.filter);
    this.effects = context.createGain();
    this.effects.gain.value = 0.75;
    this.effects.connect(this.master);
    this.echo = context.createDelay(1);
    this.echo.delayTime.value = 0.357;
    const feedback = context.createGain();
    feedback.gain.value = 0.32;
    const wet = context.createGain();
    wet.gain.value = 0.35;
    this.echo.connect(feedback).connect(this.echo);
    this.echo.connect(wet).connect(this.music);
    this.sides = [-0.45, 0.45].map(pan => {
      const side = context.createStereoPanner();
      side.pan.value = pan;
      side.connect(this.music);
      return side;
    }) as [StereoPannerNode, StereoPannerNode];
    this.noiseBuffer = context.createBuffer(1, context.sampleRate, context.sampleRate);
    const data = this.noiseBuffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    const real = new Float32Array(24);
    const imaginary = new Float32Array(24);
    for (let n = 1; n < 24; n++) imaginary[n] = (2 / (n * Math.PI)) * Math.sin(n * Math.PI * 0.25);
    this.pulse = context.createPeriodicWave(real, imaginary);
  }

  setMuted(muted: boolean): void {
    this.muted = muted;
    localStorage.setItem('paint-it-back.muted', muted ? '1' : '0');
    if (this.context) this.master.gain.setTargetAtTime(muted ? 0 : 0.8, this.context.currentTime, 0.03);
  }
  pause(paused: boolean): void {
    if (this.context) void (paused ? this.context.suspend() : this.context.resume());
  }

  /** 0 = grey world, muffled; 1 = full color, open and with the melody. */
  setColor(color: number): void {
    this.color = color;
    if (!this.context) return;
    this.filter.frequency.setTargetAtTime(480 * 2 ** (color * 5.2), this.context.currentTime, 0.25);
  }

  play(name: 'field' | 'boss' | null): void {
    const song = name === 'field' ? FIELD : name === 'boss' ? BOSS : null;
    if (!this.context || song === this.song) return;
    this.song = song;
    this.step = 0;
    this.nextTime = this.context.currentTime + 0.06;
    clearInterval(this.timer);
    if (song) this.timer = window.setInterval(() => this.schedule(), 25);
  }

  private schedule(): void {
    const { context, song } = this;
    if (!context || !song || context.state !== 'running') return;
    if (this.nextTime < context.currentTime - 0.3) this.nextTime = context.currentTime + 0.03;
    const length = 60 / song.bpm / 4;
    while (this.nextTime < context.currentTime + 0.12) {
      const bar = Math.floor(this.step / 16) % song.chords.length;
      const at = this.step % 16;
      const time = this.nextTime + (at % 2 ? length * 0.12 : 0);
      const chord = song.chords[bar];
      if (song.bass[at] === 'x')
        this.tone('triangle', hertz(chord[0] + (at === 13 ? 12 : 0)), 0, length * 1.7, 0.19, time, this.music);
      if (at % 2 === 0) {
        const note = chord[song.arp[at / 2]];
        this.tone('pulse', hertz(note + 12), 0, length * 1.5, 0.15, time, this.sides[(at / 2) % 2], true);
      }
      if (at === 0)
        for (const note of chord.slice(1, 4))
          this.tone('sawtooth', hertz(note), 0, length * 15, 0.042, time, this.music, false, 0.08);
      if (song.kick[at] === 'x') this.drum('kick', time);
      if (song.snare[at] === 'x' && this.color > 0.12) this.drum('snare', time);
      if (song.hat[at] === 'x' && this.color > 0.25) this.drum('hat', time, at % 4 === 0 ? 1 : 0.55);
      if (at % 2 === 0 && this.color > 0.3) {
        const line = song.lead[bar % song.lead.length].split(' ');
        const symbol = line[at / 2];
        if (symbol !== '-' && symbol !== '.') {
          let hold = 1;
          while (line[at / 2 + hold] === '-') hold++;
          this.tone(
            'pulse',
            hertz(midi(symbol)),
            0,
            length * 2 * hold * 0.92,
            0.27 * Math.min(1, (this.color - 0.3) * 2.2),
            time,
            this.music,
            true,
            0.012,
            true,
          );
        }
      }
      this.step++;
      this.nextTime += length;
    }
  }

  private tone(
    wave: Wave,
    from: number,
    to: number,
    length: number,
    gain: number,
    time: number,
    output: AudioNode,
    echo = false,
    attack = 0.004,
    vibrato = false,
  ): void {
    const { context } = this;
    if (!context) return;
    const oscillator = context.createOscillator();
    if (wave === 'pulse') oscillator.setPeriodicWave(this.pulse);
    else oscillator.type = wave;
    oscillator.frequency.setValueAtTime(from, time);
    if (to) oscillator.frequency.exponentialRampToValueAtTime(Math.max(20, to), time + length);
    if (vibrato && length > 0.25) {
      const lfo = context.createOscillator();
      lfo.frequency.value = 5.6;
      const depth = context.createGain();
      depth.gain.setValueAtTime(0, time);
      depth.gain.linearRampToValueAtTime(from * 0.007, time + 0.3);
      lfo.connect(depth).connect(oscillator.frequency);
      lfo.start(time);
      lfo.stop(time + length + 0.05);
    }
    const envelope = context.createGain();
    envelope.gain.setValueAtTime(0.0001, time);
    envelope.gain.exponentialRampToValueAtTime(gain, time + attack);
    envelope.gain.exponentialRampToValueAtTime(0.0001, time + Math.max(attack + 0.02, length));
    oscillator.connect(envelope);
    envelope.connect(output);
    if (echo) envelope.connect(this.echo);
    oscillator.start(time);
    oscillator.stop(time + length + 0.06);
  }

  private noise(
    type: BiquadFilterType,
    from: number,
    to: number,
    q: number,
    length: number,
    gain: number,
    time: number,
    output: AudioNode,
    attack = 0.002,
  ): void {
    const { context } = this;
    if (!context) return;
    const source = context.createBufferSource();
    source.buffer = this.noiseBuffer;
    source.loop = true;
    const filter = context.createBiquadFilter();
    filter.type = type;
    filter.Q.value = q;
    filter.frequency.setValueAtTime(from, time);
    filter.frequency.exponentialRampToValueAtTime(Math.max(30, to), time + length);
    const envelope = context.createGain();
    envelope.gain.setValueAtTime(0.0001, time);
    envelope.gain.exponentialRampToValueAtTime(gain, time + attack);
    envelope.gain.exponentialRampToValueAtTime(0.0001, time + length);
    source.connect(filter).connect(envelope).connect(output);
    source.start(time, Math.random() * 0.8);
    source.stop(time + length + 0.03);
  }

  private drum(kind: 'kick' | 'snare' | 'hat', time: number, level = 1): void {
    if (kind === 'kick') {
      this.tone('sine', 160, 52, 0.12, 0.4, time, this.music);
      this.noise('lowpass', 1800, 300, 0.5, 0.02, 0.25, time, this.music);
    } else if (kind === 'snare') {
      this.noise('bandpass', 1900, 1500, 0.7, 0.14, 0.46, time, this.music);
      this.tone('triangle', 220, 150, 0.08, 0.24, time, this.music);
    } else this.noise('highpass', 8200, 7600, 0.5, 0.035, 0.2 * level, time, this.sides[1]);
  }

  sfx(
    name:
      | 'jump'
      | 'double'
      | 'shoot'
      | 'splat'
      | 'pop'
      | 'pigment'
      | 'heart'
      | 'hurt'
      | 'spring'
      | 'jar'
      | 'slime'
      | 'platform'
      | 'splash'
      | 'roar'
      | 'slam'
      | 'rub'
      | 'throw'
      | 'clang'
      | 'win'
      | 'click'
      | 'brush'
      | 'wipe'
      | 'alert'
      | 'rainbow',
    pitch = 1,
  ): void {
    const { context } = this;
    if (!context || context.state !== 'running') return;
    const t = context.currentTime;
    const out = this.effects;
    const r = 0.94 + Math.random() * 0.12;
    switch (name) {
      case 'jump':
        this.tone('pulse', 240 * r, 520 * r, 0.14, 0.16, t, out);
        break;
      case 'double':
        this.tone('pulse', 380 * r, 880 * r, 0.17, 0.15, t, out);
        this.noise('bandpass', 900, 3600, 1.2, 0.2, 0.2, t, out);
        break;
      case 'shoot':
        this.noise('bandpass', 2600 * r, 700, 1.4, 0.09, 0.3, t, out);
        this.tone('sine', 620 * r, 230, 0.09, 0.22, t, out);
        break;
      case 'splat':
        this.noise('lowpass', 2400 * r, 260, 1.2, 0.2, 0.55, t, out);
        this.tone('sine', 190 * r, 62, 0.13, 0.4, t, out);
        this.noise('bandpass', 1300 * r, 2600, 5, 0.1, 0.12, t + 0.05, out);
        break;
      case 'pop':
        this.tone('square', 520 * r, 1500, 0.07, 0.13, t, out);
        this.noise('highpass', 1500, 5000, 0.7, 0.16, 0.3, t, out);
        break;
      case 'pigment': {
        this.combo = t - this.comboAt < 0.9 ? Math.min(this.combo + 1, 14) : 0;
        this.comboAt = t;
        const scale = [0, 2, 4, 7, 9];
        const note = 76 + scale[this.combo % 5] + Math.floor(this.combo / 5) * 12;
        this.tone('pulse', hertz(note), 0, 0.09, 0.13, t, out);
        this.tone('pulse', hertz(note + 7), 0, 0.2, 0.12, t + 0.05, out);
        break;
      }
      case 'heart':
        [72, 76, 79, 84].forEach((note, i) => this.tone('triangle', hertz(note), 0, 0.2, 0.28, t + i * 0.07, out));
        break;
      case 'hurt':
        this.tone('sawtooth', 420, 90, 0.26, 0.24, t, out);
        this.noise('bandpass', 1800, 300, 1, 0.2, 0.3, t, out);
        break;
      case 'spring':
        this.tone('sine', 180, 900, 0.24, 0.35, t, out);
        this.tone('triangle', 360, 1300, 0.2, 0.16, t + 0.03, out);
        break;
      case 'jar':
        [67, 71, 74, 79, 83].forEach((note, i) => this.tone('pulse', hertz(note), 0, 0.32, 0.1, t + i * 0.08, out));
        this.noise('lowpass', 500, 2600, 3, 0.5, 0.22, t, out, 0.1);
        break;
      case 'slime':
        [79, 84, 88, 91, 96].forEach((note, i) =>
          this.tone('sine', hertz(note) * 0.92, hertz(note), 0.14, 0.24, t + i * 0.075, out),
        );
        break;
      case 'platform':
        this.tone('triangle', 330 * r, 660 * r, 0.12, 0.3, t, out);
        this.tone('triangle', 495 * r, 990 * r, 0.16, 0.22, t + 0.06, out);
        break;
      case 'splash':
        this.noise('lowpass', 900, 3200, 0.8, 0.5, 0.6, t, out, 0.02);
        this.tone('sine', 160, 50, 0.3, 0.4, t, out);
        break;
      case 'roar':
        this.tone('sawtooth', 130, 46, 0.95, 0.4, t, out, false, 0.06);
        this.tone('square', 97, 38, 1, 0.2, t, out, false, 0.05);
        this.noise('lowpass', 700, 160, 1.5, 0.9, 0.6, t, out, 0.05);
        break;
      case 'slam':
        this.tone('sine', 130, 28, 0.42, 0.95, t, out);
        this.noise('lowpass', 1500, 90, 0.8, 0.42, 0.85, t, out);
        break;
      case 'rub':
        this.noise('bandpass', 700 * r, 1500 * r, 2.4, 0.11, 0.4, t, out, 0.03);
        break;
      case 'throw':
        this.noise('bandpass', 500, 1900, 1.4, 0.18, 0.35, t, out, 0.05);
        break;
      case 'clang':
        this.tone('square', 1250 * r, 1100, 0.07, 0.11, t, out);
        this.tone('triangle', 2030 * r, 1900, 0.16, 0.12, t, out);
        break;
      case 'win':
        [60, 64, 67, 72, 76, 79, 84].forEach((note, i) => {
          this.tone('pulse', hertz(note), 0, i === 6 ? 1.1 : 0.22, 0.15, t + i * 0.105, out, false, 0.004, i === 6);
          this.tone('triangle', hertz(note - 12), 0, i === 6 ? 1.1 : 0.22, 0.24, t + i * 0.105, out);
        });
        break;
      case 'alert':
        this.tone('square', 740, 0, 0.05, 0.07, t, out);
        this.tone('square', 990, 0, 0.09, 0.08, t + 0.06, out);
        break;
      case 'rainbow':
        [72, 76, 79, 84, 88, 91, 96].forEach((note, i) =>
          this.tone('pulse', hertz(note), hertz(note + 12), 0.2, 0.1, t + i * 0.045, out),
        );
        this.noise('bandpass', 800, 5200, 1.2, 0.5, 0.3, t, out, 0.1);
        break;
      case 'click':
        this.tone('pulse', 700, 1050, 0.05, 0.1, t, out);
        break;
      case 'brush':
        this.noise('bandpass', 1500 * r * pitch, 3200 * pitch, 1.6, 0.12, 0.12, t, out, 0.03);
        break;
      case 'wipe':
        this.noise('bandpass', 420, 1600, 1.1, 1.1, 0.5, t, out, 0.25);
        break;
    }
  }
}
