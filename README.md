<div align="center">

# Limare

Fifty realtime audio effects for 48 kHz stereo, for Rust programs, with every formula written down.

[![CI](https://github.com/Herzchens/limare/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Herzchens/limare/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-1.96%2B-B7410E)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/License-MPL--2.0-3B82F6)](#license)

[Use](#-use) · [Effects](#-effects) · [How it works](#-how-it-works) · [Development](#development) · [Credits](#credits) · [Issues](https://github.com/Herzchens/limare/issues)

</div>

Limare turns a stream of music into the same music in a cathedral, around your head, slower at the same pitch, or mixed into the next song on the beat. It is the effects engine of the Discord bot [Serenya](https://github.com/Herzchens/Serenya-Bot).

- 🎚️ Rooms, plates and springs, spatial sound, tone and noise, stereo width, speed and pitch, transitions.
- 🔁 Effects change while the music plays, without a click.
- 🧮 The sections below give the formulas and the constants the code uses.
- 🛡️ No `unsafe`, no I/O, and no memory allocated while audio is processed, except when the effects change.

## 🚀 Use

Limare is not on crates.io yet:

```sh
cargo add limare --git https://github.com/Herzchens/limare
```

```rust
use limare::{Budget, Effect, Processor, Profile};

let mut profile = Profile::new();
profile.on(Effect::BassBoost)?;
profile.on(Effect::ConcertHall)?;

// Shared by all processors: one unit is about 0.1 % of a CPU core.
let budget = Budget::new(1000);
let mut processor = Processor::new(&profile, &budget)?;

// 20 ms of interleaved stereo at 48 kHz.
let input = vec![0.0_f32; 960 * 2];
let mut output = Vec::with_capacity(Processor::output_capacity(960));
processor.process(&input, &mut output);

// Another effect while it plays, and the end of the track.
profile.replace(Effect::Cathedral);
processor.swap(&profile)?;
processor.flush(&mut output);
# Ok::<(), Box<dyn std::error::Error>>(())
```

**Limits.** Audio has to be interleaved stereo `f32` at 48 kHz; resample anything else first. The constants are presets and cannot be changed from outside, apart from the tempo (0.1x to 3x) and the volume (up to 1000 %).

## 🎧 Effects

| Category | Keys |
|---|---|
| Spatial | `3d` `8d` `16d` `surround` `autopan` |
| Enhanced | `bassboost` `trebleboost` `vocalboost` `clarity` `denoise` `lofi` |
| Reverb | `small` `medium` `large` `bathroom` `chamber` `concert` `church` `cathedral` `arena` `cave` `plate` `spring` `gated` `reverse` `shimmer` `ambient` `modulated` `infinite` `vocal` |
| Stereo | `widener` `narrower` `enhancer` `swap` `mono` `left` `right` |
| Speed | `nightcore` `daycore` `slowed` `super-slowed` `sped-up` `tempo` `pitch` `slowed-reverb` |
| Transition | `fade-in` `fade-out` `smooth` `crossfade` `smart-mix` |

Effects that need the same thing, such as two rooms, exclude each other: `Profile::on` says which, and `Profile::replace` swaps them. `crossfade` and `smooth` are run by `TransitionMixer`, `smart-mix` by `TrackAnalyzer`, `smart_plan`, `BeatStretch` and `SmartMixer`.

## 🧮 How it works

Every effect is described the same way: what it does, its formula, and under the formula a table of its symbols.

[Symbols](#symbols-used-everywhere) · [Order](#order-of-the-chain) · [Filters](#filters) · [Limiter](#limiter) · [Enhanced](#enhanced) · [Stereo](#stereo) · [Spatial](#spatial) · [Reverb](#reverb) · [Speed and pitch](#speed-and-pitch) · [Transitions](#transitions) · [Smart Mix](#smart-mix)

### Symbols used everywhere

These mean the same in every section. All other symbols only belong to the formula above their table.

| Symbol | Meaning |
|---|---|
| $`x,\ y`$ | sound going in, sound coming out |
| $`n`$ | number of the sample |
| $`t`$ | time in seconds |
| $`F_s`$ | sample rate, 48000 Hz |
| $`L,\ R`$ | left and right channel |
| $`M = (L+R)/2`$ | middle: what both channels share |
| $`S = (L-R)/2`$ | sides: what differs, so $`L = M+S`$ and $`R = M-S`$ |
| $`L',\ R',\ S'`$ | the same after the effect |
| $`G`$ | gain in dB; 0 dB changes nothing |
| $`g`$ | gain as a factor, $`g = 10^{G/20}`$ |
| $`z^{-d}`$ | a delay of $`d`$ samples, inside a transfer function $`H(z)`$ |
| $`\text{limit}(v)`$ | $`v`$, but at least 0 and at most 1 |
| $`\text{LP}_f,\ \text{HP}_f`$ | low-pass and high-pass filter at the frequency $`f`$ |

Three words also come back often:

- **Trim** is a fixed gain at the end of an effect that leaves room for what it made louder.
- **Wet** is the sound of the effect alone, **dry** the sound without it.
- A value that **follows in 20 ms** is smoothed, so that it does not jump:

```math
y[n] = k\,y[n-1] + (1-k)\,x[n], \qquad k = e^{-1/(F_s\,\tau)}
```

| Symbol | Meaning |
|---|---|
| $`\tau`$ | the time it follows in, in seconds; by then it has gone 63 % of the way |
| $`k`$ | how much of the last value is kept |

A mean, power or level **over 10 ms** is smoothed in the same way, with $`\tau`$ = 10 ms. Where no channel is named, it is the mean of both.

### Order of the chain

1. Speed and pitch, with the room of `slowed-reverb`
2. `denoise`, then `lofi`
3. The other enhanced effects
4. Stereo
5. Spatial, without `8d` and `16d`
6. Reverb
7. `8d`, `16d`
8. Volume
9. Limiter
10. `fade-in`, `fade-out`

Noise is told from music before anything is lifted. `8d` and `16d` come after the reverb, because a room behind them would fill the side they have just left. Without an effect, and at a volume of 100 %, the chain is empty and the output is the input, bit for bit.

**Changing effects.** The new chain is first fed the last half second of the source and then faded in over 40 ms. Both start the fade at the same moment of the source. The gain of the new one is

```math
g(u) = \frac{1-\cos \pi u}{2}
```

| Symbol | Meaning |
|---|---|
| $`u`$ | how far the fade is, from 0 to 1 |

### Filters

#### Second order

These are the filters of the [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) by Robert Bristow-Johnson. They run in transposed direct form II with 64-bit state.

```math
H(z) = \frac{b_0 + b_1 z^{-1} + b_2 z^{-2}}{a_0 + a_1 z^{-1} + a_2 z^{-2}}
```

| Symbol | Meaning | Value |
|---|---|---|
| $`f_0`$ | frequency of the filter in Hz | given per effect |
| $`G`$ | gain in dB | given per effect |
| $`Q`$ | how narrow the filter is | given per effect, otherwise $`1/\sqrt2`$ (Butterworth) |
| $`\sigma`$ | how steep a shelf is, used instead of $`Q`$ | given per effect |
| $`\omega`$ | the frequency as an angle | $`2\pi f_0/F_s`$ |
| $`A`$ | square root of the gain factor | $`10^{G/40}`$ |
| $`\alpha`$ | width of the filter | $`\sin\omega/(2Q)`$ |

| Filter | $`b_0,\ b_1,\ b_2`$ | $`a_0,\ a_1,\ a_2`$ |
|---|---|---|
| Low-pass | $`\frac{1-\cos\omega}{2},\ 1-\cos\omega,\ \frac{1-\cos\omega}{2}`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| High-pass | $`\frac{1+\cos\omega}{2},\ -(1+\cos\omega),\ \frac{1+\cos\omega}{2}`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| Band-pass | $`\alpha,\ 0,\ -\alpha`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| Peak | $`1+\alpha A,\ -2\cos\omega,\ 1-\alpha A`$ | $`1+\alpha/A,\ -2\cos\omega,\ 1-\alpha/A`$ |

A band-pass from $`f_1`$ to $`f_2`$ has $`f_0 = \sqrt{f_1 f_2}`$ and $`Q = f_0/(f_2-f_1)`$.

**Low shelf**, which lifts or lowers what is below $`f_0`$. At $`f_0`$ itself it has half of its gain in dB:

```math
\begin{aligned}
b_0 &= A\,[(A+1)-(A-1)\cos\omega+\beta] & a_0 &= (A+1)+(A-1)\cos\omega+\beta\\
b_1 &= 2A\,[(A-1)-(A+1)\cos\omega] & a_1 &= -2\,[(A-1)+(A+1)\cos\omega]\\
b_2 &= A\,[(A+1)-(A-1)\cos\omega-\beta] & a_2 &= (A+1)+(A-1)\cos\omega-\beta
\end{aligned}
```

| Symbol | Meaning | Value |
|---|---|---|
| $`\alpha`$ | width, from the steepness | $`\frac{\sin\omega}{2}\sqrt{(A+1/A)(1/\sigma-1)+2}`$ |
| $`\beta`$ | short for | $`2\sqrt{A}\,\alpha`$ |

**High shelf**, for what is above $`f_0`$: the same with $`-\cos\omega`$ in place of $`\cos\omega`$, and the signs of $`b_1`$ and $`a_1`$ turned.

#### First order

| Filter | Formula | Values |
|---|---|---|
| Low-pass | $`y[n] = (1-q)\,x[n] + q\,y[n-1]`$ | $`q = e^{-2\pi f_0/F_s}`$ |
| DC blocker | $`H(z) = \dfrac{1-z^{-1}}{1-q\,z^{-1}}`$ | $`q`$ as above |
| Shelf | $`H(z) = \dfrac{(g_H K + g_L W) + (g_L W - g_H K)\,z^{-1}}{(K + W) + (W - K)\,z^{-1}}`$ | $`K = 2F_s,\ \ W = 2F_s\tan(\pi f_0/F_s)`$ |

| Symbol | Meaning |
|---|---|
| $`g_L`$ | gain of the shelf at 0 Hz |
| $`g_H`$ | gain of the shelf at 24 kHz |

#### All-pass

Changes when frequencies arrive, but not how loud they are:

```math
A_{d,\,k}(z) = \frac{k + z^{-d}}{1 + k\,z^{-d}}
```

| Symbol | Meaning |
|---|---|
| $`d`$ | delay in samples |
| $`k`$ | strength, between -1 and 1 |

Two fixed chains of them scatter the phases of a sound, each in its own way. Several effects use them:

```math
\Delta_1 = A_{142,\,0.5}\;A_{233,\,-0.45}\;A_{379,\,0.4}, \qquad \Delta_2 = A_{167,\,-0.5}\;A_{277,\,0.45}\;A_{419,\,-0.4}
```

#### Delay between two samples

A cubic through four neighbours gives the value between the second and the third:

```math
\begin{aligned}
y &= \sum_{j=-1}^{2} h_j\;x[n-m-j]\\[6pt]
h_{-1} &= -\frac{\mu(\mu-1)(\mu-2)}{6} & h_0 &= \frac{(\mu+1)(\mu-1)(\mu-2)}{2}\\
h_1 &= -\frac{(\mu+1)\,\mu\,(\mu-2)}{2} & h_2 &= \frac{(\mu+1)\,\mu\,(\mu-1)}{6}
\end{aligned}
```

| Symbol | Meaning |
|---|---|
| $`m`$ | whole samples of the delay |
| $`\mu`$ | the rest of it, from 0 to 1 |
| $`h_j`$ | weight of each neighbour |

### Limiter

Lets no sample go above 0.98, so the output never clips. It runs after any effect except the fades, and at a volume above 100 %, and delays the sound by 63 samples (1.3 ms).

**1. The gain each sample needs:**

```math
r[n] = \min\left(1,\ \frac{0.98}{\max(\lvert L[n]\rvert,\ \lvert R[n]\rvert)}\right)
```

**2. The lowest of the last 64:**

```math
m[n] = \min\big(r[n],\ r[n-1],\ \dots,\ r[n-63]\big)
```

**3. Down at once, back up slowly:**

```math
h[n] = \begin{cases} m[n] & \text{if } m[n] \lt h[n-1]\\ k\,h[n-1] + (1-k)\,m[n] & \text{otherwise}\end{cases}
```

**4. The mean of 64 of these turns the delayed sound down:**

```math
y[n] = x[n-63]\cdot\frac{h[n] + h[n-1] + \dots + h[n-63]}{64}
```

| Symbol | Meaning |
|---|---|
| $`r`$ | gain that one sample needs |
| $`m`$ | lowest gain needed lately |
| $`h`$ | gain with a slow way back |
| $`k`$ | makes the way back follow in 80 ms |

Every $`h`$ in the mean is at most the gain that the delayed sample needs. So the ceiling holds, and the gain is already down when the peak arrives.

### Enhanced

These effects are made of the filters above:

| Effect | Filter | Frequency | Gain | $`Q`$ or $`\sigma`$ |
|---|---|---|---|---|
| `bassboost` | high-pass | 24 Hz | | |
| | low shelf | 110 Hz | +9 dB | σ 0.9 |
| | peak | 320 Hz | -2 dB | Q 0.8 |
| | trim | | -3.5 dB | |
| `trebleboost` | high shelf | 3.5 kHz | +4.5 dB | σ 0.8 |
| | peak | 6.5 kHz | -1 dB | Q 1.8 |
| | high shelf | 10.5 kHz | +3 dB | σ 0.8 |
| | trim | | -1 dB | |
| | de-esser peak | 7 kHz | 0 to -4 dB | Q 2.2 |
| `vocalboost`, middle only | peak | 280 Hz | -3 dB | Q 0.9 |
| | peak | 2.8 kHz | +3.5 dB | Q 0.8 |
| | peak | 6.5 kHz | +1 dB | Q 1.2 |
| | trim, all | | -1 dB | |
| `clarity` | peak | 260 Hz | -3 dB | Q 1 |
| | peak | 850 Hz | -0.8 dB | Q 1 |
| | peak | 3.2 kHz | +3 dB | Q 0.8 |
| | high shelf | 8.5 kHz | +3.5 dB | σ 0.8 |
| | moving peak | 300 Hz | 0 to -3 dB | Q 0.94 |

What moves with the music is explained next.

#### `trebleboost`: de-esser

Turns 7 kHz down where an "s" would get sharp:

```math
G = -\min\big(4,\ 0.6\,\max(0,\ e + 8)\big), \qquad e = 10\log_{10}\frac{E_{\text{s}}}{E_{\text{all}}}
```

| Symbol | Meaning |
|---|---|
| $`G`$ | gain of the de-esser peak in dB; follows in 3 ms down and 80 ms back up |
| $`E_{\text{s}}`$ | power from 5 to 9 kHz, over 10 ms, before the filters of the table |
| $`E_{\text{all}}`$ | power of everything, measured the same way |
| $`e`$ | how strong the "s" is, in dB |

#### `vocalboost`

Does not separate the voice. It lifts quiet syllables but not pauses, and the sides give way where the middle leads.

**1. Is there a voice, or a pause?**

```math
w = \text{limit}\left(\frac{20 - q}{6}\right), \qquad q = \ell_{\text{usual}} - \ell_{\text{now}}
```

**2. Gain of the middle and of the sides:**

```math
\begin{aligned}
G_M &= w\cdot\min\big(4,\ \max(0,\ q/2)\big)\\
G_S &= -6\,w\cdot\text{limit}\left(\frac{\ell_{\text{now}}-\ell_{\text{sides}}+6}{12}\right)
\end{aligned}
```

**3. Only the band of the voice is turned up or down**, before the filters of the table:

```math
y = x + (g-1)\,B(x)
```

| Symbol | Meaning |
|---|---|
| $`B`$ | the band from 350 Hz to 5 kHz, where a voice is understood |
| $`\ell_{\text{now}}`$ | level of $`B(M)`$ now, in dB; follows in 5 ms up and 80 ms down |
| $`\ell_{\text{usual}}`$ | its usual level; 0.4 s up and 3 s down |
| $`\ell_{\text{sides}}`$ | level of $`B(S)`$; 20 ms up and 200 ms down |
| $`q`$ | how much quieter than usual the middle is |
| $`w`$ | 1 in a voice; 0 in a pause, where the middle is 20 dB quieter than usual |
| $`G_M,\ G_S`$ | gains in dB; 0 when $`\ell_{\text{now}}`$ is below -60 dB |
| $`g`$ | $`G_M`$ or $`G_S`$ as a factor; follows in 20 ms |

#### `clarity`: moving cut

Takes mud away at 300 Hz, but less of it when a drum hits:

```math
G = -\min\big(3,\ 0.4\,\max(0,\ e - 3)\big)\cdot \exp(-2\Phi), \qquad e = 10\log_{10}\frac{P_{\text{low}}}{P_{\text{high}}}
```

```math
\Phi = \frac{\sum_k \max\big(0,\ \lvert X_{\text{now}}[k]\rvert-\lvert X_{\text{last}}[k]\rvert\big)}{\sum_k \lvert X_{\text{last}}[k]\rvert}
```

| Symbol | Meaning |
|---|---|
| $`G`$ | gain of the moving peak in dB; follows in 20 ms down and 150 ms back up |
| $`P_{\text{low}}`$ | power from 180 to 500 Hz |
| $`P_{\text{high}}`$ | power from 1.5 to 4.5 kHz |
| $`e`$ | how muddy it is, in dB |
| $`\Phi`$ | how much the spectrum just rose, as it does when a drum hits |
| $`X_{\text{now}},\ X_{\text{last}}`$ | spectrum of the middle in this frame and the one before: 1024 samples, every 512, under the square root of a Hann window |
| $`k`$ | number of the frequency in the spectrum |

#### `denoise`

Learns the noise from the quietest moments and turns down what is not above it. It works on spectra of 2048 samples, every 512, under the square root of a Hann window before and after.

**1. Find the noise.**

- The power of each frequency, over both channels, is smoothed with 80 ms. Its lowest value over the last 8 s is what remains when nothing plays.
- Of these values the median is taken in bands of a third of an octave, at least 8 frequencies wide. A few held notes do not move a median.
- Times 2.2 it is the noise $`\lambda`$: the minimum of a noise lies below its mean, here by about that factor.
- $`\lambda`$ stays at least 17 dB below the loudest the band has been, which is forgotten with 20 s, unless it is under -42 dBFS. Between the bands it is interpolated.

**2. Compare the sound with it:**

```math
\gamma = \frac{\lvert X\rvert^2}{\lambda}, \qquad \xi = \max\big(0.003,\ 0.96\,g_{\text{last}}^2\,\gamma_{\text{last}} + 0.04\,\max(0,\ \gamma-1)\big)
```

**3. Gain of each frequency**, by the rule of Wolfe and Godsill:

```math
g = \min\left(1,\ \frac{\xi + \sqrt{\xi^2 + (1+\xi)\,\xi/\gamma}}{2\,(1+\xi)}\right)
```

No frequency is turned down by more than 18 dB, and both channels get the same gain.

| Symbol | Meaning |
|---|---|
| $`\lvert X\rvert^2`$ | power of the sound at one frequency, the mean of both channels |
| $`\lambda`$ | power of the noise there |
| $`\gamma`$ | how far the sound is above the noise, in this frame |
| $`\xi`$ | the same, steadied by the frame before |
| $`g_{\text{last}},\ \gamma_{\text{last}}`$ | $`g`$ and $`\gamma`$ of the frame before |

#### `lofi`

A worn tape. Both channels run on the same one.

**1. Wow and flutter:** the tape runs a little unevenly, which is a delay that moves:

```math
d(t) = 48 + F_s\,\big(0.0006\sin(2\pi\cdot 0.6\,t) + 0.00004\sin(2\pi\cdot 7.3\,t)\big)\ \text{samples}
```

**2. Band limits:** high-pass at 90 Hz, and a fourth-order Butterworth low-pass at 7.6 kHz (two filters, $`Q`$ 0.541 and 1.307).

**3. Saturation:**

```math
f(x) = \frac{\tanh\big(D\,(x+b)\big) - \tanh(D\,b)}{D\,\big(1-\tanh^2(D\,b)\big)}
```

| Symbol | Meaning | Value |
|---|---|---|
| $`D`$ | how hard the tape is driven | 1.6 |
| $`b`$ | makes it asymmetric, like a tape | 0.12 |

Quiet sound passes almost unchanged. This step runs at twice the sample rate, through 33-tap Kaiser filters ($`\beta = 7`$).

**4. DC blocker** at 10 Hz and a gain of 1.3.

**5. Rounding to 12 bits:**

```math
y = \frac{\text{round}(2^{11}\,x + u_1 - u_2)}{2^{11}}
```

The result stays within what 12 bits can hold, -1 to $`1-2^{-11}`$. $`u_1`$ and $`u_2`$ are random numbers from 0 to 1. They turn the error of the rounding into an even hiss.

**6. Noise** from 300 Hz to 6 kHz at -60 dBFS, different in each channel.

### Stereo

| Effect | What it does |
|---|---|
| `mono` | $`L' = R' = M`$ |
| `swap` | $`L' = R,\ \ R' = L`$ |
| `narrower` | $`S' = S/2`$ |
| `left`, `right` | the [pan](#pan) below, at $`p = -0.6`$ and $`p = 0.6`$ |
| `widener` | $`S' = E_w(S) + 0.32\,D(M)`$, trim -1.5 dB |
| `enhancer` | $`S' = S + w\,\big(E_e(S) - S\big) + 0.12\,D(M)`$ |

| Symbol | Meaning |
|---|---|
| $`E_w`$ | high shelf at 300 Hz, +6 dB, σ 0.8 |
| $`E_e`$ | low shelf at 180 Hz, -3.5 dB, σ 0.8; high shelf at 1.2 kHz, +4.5 dB, σ 0.8; peak at 3.5 kHz, +1.5 dB, Q 1 |
| $`D`$ | scattered copy: high-pass at 400 Hz, then the all-passes $`\Delta_1`$ |
| $`w`$ | how much of $`E_e`$ is used, see below |

The scattered copy of the middle widens even music that is nearly mono. It cancels out when the result is played in mono.

**`enhancer`** does more the more the channels have in common:

```math
w = 0.5 + 0.5\,\text{limit}\left(\frac{\rho+0.2}{0.7}\right), \qquad \rho = \frac{\overline{L\,R}}{\sqrt{\overline{L^2}\cdot\overline{R^2}}}
```

| Symbol | Meaning |
|---|---|
| $`\rho`$ | how alike the channels are: 1 the same, 0 unrelated, -1 opposite |
| $`\overline{L\,R}`$ and so on | mean over 100 ms |

#### Pan

The far channel moves over instead of being turned down, so no instrument is lost, and what is in the middle keeps its power. To the left:

```math
\begin{aligned}
L' &= g\,(L + R\cos\theta)\\
R' &= g\,R\sin\theta
\end{aligned}
\qquad
g = \sqrt{\frac{2}{(1+\cos\theta)^2+\sin^2\theta}}
```

| Symbol | Meaning |
|---|---|
| $`p`$ | position: -1 left, 0 middle, 1 right |
| $`\theta`$ | $`(1-\lvert p\rvert)\cdot 90°`$ |
| $`g`$ | keeps the power of the middle |

To the right, $`L`$ and $`R`$ change places.

### Spatial

#### The head

A sound from the side reaches the far ear later and with less treble.

**Later**, after Woodworth, for a round head:

```math
T(\theta) = \frac{r}{v}\,(\theta + \sin\theta)
```

**Duller**, after Brown and Duda, as a filter for one ear, made digital by the bilinear transform:

```math
H(s) = \frac{1+g_\infty\,\tau s}{1+\tau s}, \qquad \tau = \frac{r}{2v}, \qquad g_\infty = 1.05 + 0.95\cos\left(\frac{\phi}{150°}\cdot 180°\right)
```

| Symbol | Meaning | Value |
|---|---|---|
| $`T`$ | how much later, in seconds | at most 31.5 samples |
| $`\theta`$ | angle of the source from the front, up to 90° (in radians); behind it is mirrored | |
| $`r`$ | radius of the head | 8.75 cm |
| $`v`$ | speed of sound | 343 m/s |
| $`\phi`$ | angle between the source and this ear | |
| $`g_\infty`$ | gain of the highest frequencies at this ear | |
| $`\tau`$ | time constant of the head | |
| $`s`$ | frequency in the Laplace domain | |

#### `3d`

Puts the sides on two virtual speakers at ±30°. The middle is left alone: from two speakers it would reach each ear twice, which hollows out voices.

```math
\begin{aligned}
L' &= M + (1.2\,S - 0.5\,S_{\text{far}}) + e_L\\
R' &= M - (1.2\,S - 0.5\,S_{\text{far}}) + e_R
\end{aligned}
```

| Symbol | Meaning |
|---|---|
| $`S_{\text{far}}`$ | the sides as the far ear hears them: 12.5 samples later, through $`H(s)`$ at $`\phi = 120°`$ ($`g_\infty = 0.281`$) |
| $`e_L,\ e_R`$ | four reflections of the same channel, above 250 Hz |

| Reflection | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| Left, samples | 331 | 557 | 883 | 1327 |
| Right, samples | 379 | 613 | 947 | 1409 |
| Gain | 0.26 | 0.21 | 0.16 | 0.12 |
| Low-pass | 6.5 kHz | 5.5 kHz | 4.5 kHz | 3.6 kHz |

Trim -0.8 dB.

#### `8d`

The FFmpeg chain `apulsator=hz=0.08:amount=0.85,aecho=0.8:0.88:40:0.4`, without its clipping. First the sound swings from ear to ear, then comes an echo:

```math
\begin{aligned}
m[n] &= x[n]\,\big(0.575 \pm 0.425\sin(2\pi\cdot 0.08\,t)\big)\\
y[n] &= 0.88\,\big(0.8\,m[n] + 0.4\,m[n-1920]\big)
\end{aligned}
```

| Symbol | Meaning |
|---|---|
| $`m`$ | the swinging sound |
| $`\pm`$ | + on the left, - on the right |
| 0.08 | turns per second |
| 1920 | the echo comes after 40 ms |

#### `autopan`

The [pan](#pan) above with a position that swings: $`p = 0.8\sin(2\pi\cdot 0.2\,t)`$.

#### `16d`

Keeps the bass of the middle where it is and moves three sources around the head:

| Source | Signal | Turns per second | Starts |
|---|---|---|---|
| Middle | $`0.95\,M_h`$ | 0.07 clockwise | in front |
| Left rest | $`\Delta_1(1.1\,S + 0.28\,M_h)`$ | 0.045 anticlockwise | left |
| Right rest | $`\Delta_2(-1.1\,S + 0.28\,M_h)`$ | 0.045 anticlockwise | right |

| Symbol | Meaning |
|---|---|
| $`M_h`$ | the middle without its bass; the bass is $`\text{LP}_{130\,\text{Hz}}(M)`$ and goes to both ears |
| $`\Delta_1,\ \Delta_2`$ | the [all-pass chains](#all-pass); they scatter the phases, so that the two are heard apart |
| $`\theta`$ | angle of the source: 0° in front, 90° at the side, 180° behind |

Each source then goes through three steps.

**1. Behind the head it loses treble:**

```math
y = x + 0.5\,\max(0,\ -\cos\theta)\,\big(\text{LP}_{3.5\,\text{kHz}}(x) - x\big)
```

**2. The far ear hears it later:**

```math
T \approx 31.48\,\lvert\sin\theta\rvert\,\big(1 - 0.346\,\lvert\cos\theta\rvert + 0.126\cos^2\theta\big)\ \text{samples}
```

This stands in for Woodworth's $`T(\theta)`$ and saves an arc sine per sample. It is within 0.35 % (0.1 samples) of it all the way round.

**3. Each ear hears bass and treble at its own gain:**

```math
y = g_{\text{low}}\,x_{\text{low}} + g_{\text{high}}\,(x - x_{\text{low}}), \qquad x_{\text{low}} = \text{LP}_{1.4\,\text{kHz}}(x)
```

| Ear | $`g_{\text{low}}`$ | $`g_{\text{high}}`$ |
|---|---|---|
| Near | $`1 + 0.2\,\lvert\sin\theta\rvert`$ | $`1 + 0.5\,\lvert\sin\theta\rvert`$ |
| Far | $`1 - 0.35\,\lvert\sin\theta\rvert`$ | $`1 - 0.8\,\lvert\sin\theta\rvert`$ |

Trim -1 dB, and then the room `small` with its wet level at -8 dB.

#### `surround`

Uses ears that were measured: the KEMAR responses of MIT at ±30° and ±110°, resampled to 48 kHz.

| Part | What is played |
|---|---|
| Middle | $`M`$ on both ears, as late as the front arrives |
| Front | the sides $`S`$ through $`1.15\,h_{\text{near}} - 0.6\,h_{\text{far}}`$ of ±30°: added on the left, subtracted on the right |
| Rear left | $`\Delta_1(0.28\,M + 0.6\,S)`$ above 200 Hz, 15 ms later |
| Rear right | $`\Delta_2(0.28\,M - 0.6\,S)`$ above 200 Hz, 15 ms later |

Here $`h_{\text{near}}`$ and $`h_{\text{far}}`$ are the measured responses of the near and the far ear. Each rear speaker reaches the ear on its side through $`h_{\text{near}}`$ of ±110° and the other one through $`h_{\text{far}}`$. Trim -1 dB.

A dummy's ear colours everything, as if yours did not. All responses therefore go through one equaliser that undoes the near front one:

```math
E = \exp\Big(\mathcal F\big\{\,c\cdot\mathcal F^{-1}\{-\tfrac12\ln P\}\big\}\Big), \qquad
c[n] = \begin{cases}1 & n = 0 \text{ or } N/2\\ 2 & 0 \lt n \lt N/2\\ 0 & n \gt N/2\end{cases}
```

| Symbol | Meaning |
|---|---|
| $`E`$ | spectrum of the equaliser |
| $`P`$ | power of the near front response, averaged over a third of an octave; $`E`$ lifts at most 15 dB over the level at 1 kHz |
| $`\mathcal F,\ \mathcal F^{-1}`$ | Fourier transform and its inverse, with $`N = 4096`$ |
| $`c`$ | makes the phase minimal: no equaliser with this spectrum delays less |

The first 512 taps are kept, the last 128 of them faded out in a straight line, and run as a partitioned convolution in blocks of 256.

### Reverb

Most rooms are one engine with the numbers of the [table of rooms](#table-of-rooms).

#### The engine

**1. Send.** A second-order high-pass and low-pass, as bass would only blur. The [single echoes](#single-echoes) start here, and for the rest the pre-delay follows.

**2. Diffusion** makes many echoes out of one. Sixteen channels, even ones from the left and odd ones from the right, each divided by $`\sqrt8`$, go three times through a delay of their own, a random sign and the matrix $`H_{16}/4`$. The steps last up to $`T_d/7`$, $`2T_d/7`$ and $`4T_d/7`$, and each multiplies the number of echoes by 16, up to 4096.

**3. Feedback.** Sixteen delay lines feed each other:

```math
\mathbf v_i[n] = \mathbf u_i[n-m_i], \qquad \mathbf u[n] = \mathbf x[n] + \tfrac14\,H_{16}\,\mathbf G\,\mathbf v[n]
```

| Symbol | Meaning |
|---|---|
| $`\mathbf x`$ | the sixteen channels from the diffusion |
| $`\mathbf u,\ \mathbf v`$ | what goes into the lines and what comes out |
| $`i`$ | number of the line, from 0 to 15 |
| $`m_i`$ | length of line $`i`$ in samples: the largest prime, different each time, up to $`m_{max}\cdot 2.5^{-i/15}`$ rounded |
| $`H_{16}`$ | Hadamard matrix of 1 and -1, which mixes all lines; divided by 4 it keeps the energy |
| $`\mathbf G`$ | gain of each line, which alone sets the decay |

The lengths are evenly spread in ratio, as equal distances would be heard as a pitch.

**4. Decay.** To fall by 60 dB in the time $`T_{60}`$, a line needs the gain

```math
g(m,\ T_{60}) = 10^{-3m/(F_s\,T_{60})}
```

| Symbol | Meaning |
|---|---|
| $`m`$ | length of the line in samples |
| $`T_{60}`$ | decay time in seconds |

Each room has three decay times: for the lows, the mids and the highs. With the gains $`g_l,\ g_m,\ g_h`$ for them, a line is turned down by $`g_m`$, a first-order shelf at 400 Hz that corrects the lows by $`g_l/g_m`$, and one at 4 kHz that corrects the highs by $`g_h/g_m`$. The output $`\mathbf v`$ is scaled by $`\sqrt{1-\overline{g_m^2}}`$ (the mean over the lines), so a long tail is not louder than a short one.

**5. Drift.** Some lines change their length, so that no resonance stands still and rings:

```math
m_i(t) = m_i + \delta\,\sin\Big(2\pi\big((0.31+0.037\,i)\,t + i/16\big)\Big)
```

$`\delta`$ is the drift in samples.

**6. Output.** Left and right add the sixteen lines with two orthogonal patterns of signs: + + - - and so on for the left, + + + + - - - - for the right. The first echoes, from the diffusion, get the weight $`e`$, and the [single echoes](#single-echoes) their gains $`g_j`$. All are divided by $`\sqrt{1 + e^2 + \sum g_j^2/2}`$.

**7. Mix.** The two gains keep the power, as long as the room is as loud as the sound and not in step with it:

```math
y = \frac{1}{\sqrt{1+r}}\,\text{dry} + \sqrt{\frac{r}{1+r}}\;\text{wet}, \qquad r = 10^{W/10}
```

| Symbol | Meaning |
|---|---|
| $`W`$ | wet level of the room in dB |
| $`r`$ | the same as a ratio of powers |

#### Table of rooms

| Column | Meaning |
|---|---|
| $`m_{max}`$ | longest line in samples: how large the room is |
| Decay | $`T_{60}`$ below 400 Hz / in between / above 4 kHz |
| $`T_d`$ | how long the diffusion lasts |
| Pre-delay | time before the room answers |
| Send | the frequencies that reach the room |
| Wet | $`W`$ |
| $`e`$ | weight of the first echoes |
| Drift | every how many lines, and by how many samples $`\delta`$ |

| Room | $`m_{max}`$ | Decay, s | $`T_d`$, ms | Pre-delay, ms | Send | Wet, dB | $`e`$ | Drift |
|---|---|---|---|---|---|---|---|---|
| `small` | 1900 | 0.5 / 0.45 / 0.3 | 18 | 0 | 180 Hz to 11 kHz | -7 | 1 | 4, 5 |
| `medium` | 2400 | 1 / 0.9 / 0.6 | 32 | 6 | 180 Hz to 11 kHz | -6.5 | 0.8 | 4, 5 |
| `large` | 2900 | 1.8 / 1.6 / 1 | 50 | 14 | 180 Hz to 11 kHz | -6 | 0.7 | 4, 5 |
| `bathroom` | 1700 | 1 / 1.15 / 0.95 | 12 | 0 | 260 Hz to 15 kHz | -4.5 | 1.1 | 4, 5 |
| `chamber` | 2500 | 1.5 / 1.35 / 0.8 | 36 | 10 | 160 Hz to 9 kHz | -6 | 0.5 | 4, 5 |
| `concert` | 3700 | 2.7 / 2.4 / 1.5 | 70 | 22 | 140 Hz to 10 kHz | -5.5 | 0.5 | 4, 5 |
| `church` | 4300 | 4.2 / 3.6 / 1.9 | 90 | 28 | 150 Hz to 8 kHz | -4.5 | 0.4 | 4, 5 |
| `cathedral` | 5300 | 7 / 6 / 2.8 | 130 | 40 | 150 Hz to 7 kHz | -3.5 | 0.3 | 4, 5 |
| `arena` | 5000 | 4.6 / 3.8 / 1.8 | 80 | 45 | 170 Hz to 7.5 kHz | -4.5 | 0.3 | 4, 6 |
| `cave` | 5600 | 6 / 4.8 / 1.2 | 110 | 20 | 120 Hz to 4.2 kHz | -2.5 | 0.5 | 4, 6 |
| `modulated` | 3100 | 2.8 / 2.5 / 1.6 | 60 | 10 | 180 Hz to 10 kHz | -4.5 | 0.3 | 1, 34 |
| `vocal` | 2600 | 1.5 / 1.6 / 1.1 | 40 | 45 | 320 Hz to 9 kHz | -6 | 0.2 | 4, 5 |
| `ambient` | 4700 | 7 / 6.5 / 3.6 | 420 | 0 | 200 Hz to 7 kHz | -2.5 | 0 | 4, 9 |
| `shimmer` | 3900 | 3.6 / 3.4 / 2.2 | 120 | 0 | 300 Hz to 9 kHz | -5.5 | 0 | 4, 9 |
| `infinite` | 3900 | 4 / 3.6 / 2.4 | 110 | 0 | 220 Hz to 7 kHz | -4 | 0 | 4, 6 |
| `slowed-reverb` | 4100 | 3.2 / 2.8 / 1.5 | 90 | 20 | 170 Hz to 7.5 kHz | -5 | 0.3 | 4, 5 |

#### Single echoes

| Room | After, ms | Gain | Position | Low-pass |
|---|---|---|---|---|
| `arena` | 61 | 0.42 | -0.7 | 6.5 kHz |
| | 83 | 0.38 | 0.6 | 6 kHz |
| | 127 | 0.32 | -0.3 | 5.2 kHz |
| | 171 | 0.27 | 0.8 | 4.6 kHz |
| | 239 | 0.2 | -0.8 | 3.8 kHz |
| `cave` | 97 | 0.5 | -0.6 | 3.6 kHz |
| | 193 | 0.42 | 0.7 | 2.9 kHz |
| | 311 | 0.33 | -0.3 | 2.3 kHz |
| | 467 | 0.24 | 0.4 | 1.8 kHz |

They are taken from the mean of both channels after the send, and do not wait for the pre-delay. At the position $`p`$, from -1 to 1, the gain of an echo is multiplied by $`\sqrt{(1-p)/2}`$ on the left and by $`\sqrt{(1+p)/2}`$ on the right.

#### `shimmer`

Feeds its own tail back to the send with a gain of 0.5, an octave higher and 96 ms later. Each round moves the sound up and out of the send, so it ends.

#### `infinite`

Captures for 4 s, freezes for 6 s, lets go and begins again. In between it changes over 0.5 s:

```math
\mathbf G' = (1-u)\,\mathbf G + u
```

$`u`$ goes from 0 (a normal room) to 1 (frozen) along a raised cosine, and the input is turned down by $`1-u`$. The drift stops in the same way: a frozen line stays at $`m_i`$. So nothing decays, because the matrix loses nothing.

#### `plate`

The plate of Dattorro: four all-passes, and then two halves that feed each other. All delays are the published ones, in samples at 29761 Hz, and are scaled to 48 kHz.

| Setting | Value |
|---|---|
| Input | the middle, 130 Hz to 12 kHz |
| First all-passes | 142 and 107 with $`k = 0.75`$, 379 and 277 with $`k = 0.625`$ |
| Each half | all-pass ($`k = -0.7`$), delay, low-pass at 8 kHz, gain 0.62, all-pass ($`k = 0.5`$), delay |
| One half | 672, 4453, 1800, 3720 |
| Other half | 908, 4217, 2656, 3163 |
| Into each half | the input and 0.62 times the end of the other half |
| Movement | the first all-pass of each half by ±16, once a second; one as a sine, one as a cosine |
| Mix | $`y = 0.85\,\text{dry} + 0.45\,\text{wet}`$ |

#### `gated`

The same plate behind a gate that listens to the dry signal.

| Setting | Value |
|---|---|
| Opens | above -30 dB, measured over 10 ms, in 5 ms |
| Closes | 180 ms after the sound falls below -38 dB, in 60 ms |
| Shape of both | raised cosine |
| Mix | $`y = 0.75\,\text{dry} + 0.6\,g\,\text{wet}`$, where $`g`$ is the gate from 0 to 1 |

#### `spring`

After Välimäki, Parker and Abel, one spring per channel, above 150 Hz. A Linkwitz-Riley crossover at 3.2 kHz feeds two loops. In each, a chain of all-passes delays some frequencies more than others, and that is the chirp of a spring:

```math
H(z) = \frac{z^{-D}\,C(z)}{1 - g\,z^{-D}\,C(z)\,F(z)}, \qquad C(z) = \left(\frac{a+z^{-K}}{1+a\,z^{-K}}\right)^{J}
```

| Symbol | Meaning | Low loop | High loop |
|---|---|---|---|
| $`D`$ | delay of the loop, in samples | 45 ms | 29 ms |
| $`C`$ | the chain that makes the chirp | | |
| $`J`$ | number of all-passes in it | 32 | 18 |
| $`K`$ | delay of each, in samples | 7 | 1 |
| $`a`$ | strength of each | -0.52 | 0.58 |
| $`F`$ | low-pass in the loop | 4 kHz | 9 kHz |
| $`T_{60}`$ | decay time without $`F`$ | 2.2 s at 1 kHz | 1.2 s at 5 kHz |
| | with $`F`$, which also takes some away | 1.85 s | 0.7 s |
| $`g`$ | gain of the loop | see below | see below |

$`g`$ is the decay formula of the engine, $`g(m, T_{60})`$, for one whole round $`m = D + \tau_C + \tau_F`$ at the frequency given with $`T_{60}`$. $`\tau_F`$ is the delay of the low-pass, and $`\tau_C`$ that of the chain:

```math
\tau_C(\omega) = \frac{J\,K\,(1-a^2)}{1+a^2+2a\cos K\omega}
```

On the right, $`D`$ is 0.87 times as long. Mix: $`y = 0.85\,\text{dry} + 0.32\,\text{wet}`$.

#### `reverse`

A convolution with decaying noise, played backwards. The dry sound waits for its end, so the swell leads up to it.

| Setting | Value |
|---|---|
| Length | 0.75 s |
| $`T_{60}`$ | 0.75 s |
| Low-pass | 7 kHz, before the decay |
| Energy | 1 |
| Noise | different in each channel |
| Wet | -4.5 dB |

### Speed and pitch

| Effect | Speed | Pitch |
|---|---|---|
| `nightcore` | 5/4 | moves along |
| `daycore` | 17/20 | moves along |
| `slowed`, `slowed-reverb` | 0.85 | stays |
| `super-slowed` | 0.70 | stays |
| `sped-up` | 1.25 | stays |
| `tempo` | 0.1 to 3, 1.10 if not set | stays |
| `pitch` | 1 | +2 semitones |

#### Resampling

For what moves the pitch along. The output reads the source at the speed $`v`$, $`y[n] = x(n\,v)`$. Values between two samples come from 64 neighbours, 32 on each side, each with the weight

```math
h(d) = \frac{\sin \pi c\,d}{\pi c\,d}\cdot\frac{I_0\Big(\beta\sqrt{1-(d/32)^2}\Big)}{I_0(\beta)}
```

| Symbol | Meaning | Value |
|---|---|---|
| $`v`$ | speed | from the table |
| $`d`$ | distance of the neighbour in samples; $`h(0) = 1`$ | between -32 and 32 |
| $`c`$ | cutoff, as a part of half the sample rate | $`0.91\,\min(1,\ 1/v)`$ |
| $`\beta`$ | shape of the Kaiser window | 9 |
| $`I_0`$ | modified Bessel function of order 0 | |

The weights are stored for 512 positions between two samples, each set scaled to a sum of 1, and interpolated in between.

#### Stretching

For what keeps the pitch. It is a phase vocoder in three bands: long frames keep the notes of a chord apart, short ones keep drums sharp.

| Band | Frame | Step |
|---|---|---|
| below 800 Hz | 4096 | 1024 |
| 800 Hz to 4 kHz | 2048 | 512 |
| above 4 kHz | 1024 | 256 |

Frames have a Hann window before and after. The bands meet over a third of an octave, with weights that add up to 1.

Frames overlap four times. For a frame to fit the last one, every tone in it must go on where it was. So two spectra are taken from the source: one at the frame, one a step before it. How far a tone turned between them is measured, not estimated:

```math
Y_j[k] = X_j[k]\cdot\frac{Z}{\lvert Z\rvert}, \qquad Z = Y_{j-1}[p]\cdot\text{conj}\big(B_j[p]\big)
```

| Symbol | Meaning |
|---|---|
| $`j`$ | number of the output frame |
| $`X_j`$ | spectrum of the source around the sample $`j\cdot\text{step}\cdot v`$ |
| $`B_j`$ | spectrum of the source one step before that |
| $`Y_j`$ | spectrum of the output frame |
| $`k`$ | number of the frequency |
| $`p`$ | the peak of the tone that $`k`$ belongs to, found in the power of both channels; $`Z`$ is taken from the louder one |
| $`Z/\lvert Z\rvert`$ | the turn that joins the frame to the last one |
| $`\text{conj}`$ | complex conjugate: turns the angle around |

Two tones are divided at the quietest frequency between them. All frequencies of a tone and both channels turn by the same angle, which keeps its shape and its place between the speakers.

A drum begins where the next step has, on average, more than 6 times the high-frequency power of what came just before, measured on the difference between samples. There $`Y_j = X_j`$, and the drum keeps its attack.

#### Pitch

For $`s`$ semitones: stretch to the speed $`1/f`$, then resample at the speed $`f`$, with $`f = 2^{s/12}`$.

### Transitions

In all of them $`u`$ goes from 0 at the start to 1 at the end.

| Effect | Time | Formula |
|---|---|---|
| `fade-in` | 3 s | $`y = x\,(1-\cos\pi u)/2`$ |
| `fade-out` | 5 s | the same, backwards |
| `crossfade` | 5 s | $`y = w_1 x_1 + w_2 x_2`$ |
| `smooth` | 8 s | $`y = k\,(w_1 x_1 + w_2 x_2)`$ |

The fades count the time of the source.

| Symbol | Meaning |
|---|---|
| $`x_1,\ x_2`$ | the song that ends and the one that begins |
| $`w_1 = \cos(\pi u/2)`$ | gain of the first |
| $`w_2 = \sin(\pi u/2)`$ | gain of the second; together they keep the power of two songs that have nothing in common |
| $`k`$ | correction of `smooth`, below |

**`smooth`.** Two songs that happen to agree would get louder in the middle, so the sum is turned down by what they have in common:

```math
k = \min\left(1,\ \sqrt{\frac{P_0}{P_0 + 2\,w_1 w_2\,P_{12}}}\right), \qquad P_0 = w_1^2 P_1 + w_2^2 P_2
```

| Symbol | Meaning |
|---|---|
| $`P_1,\ P_2`$ | power of each song, over 50 ms |
| $`P_{12}`$ | mean of $`x_1 x_2`$, over 50 ms: what they have in common |
| $`P_0`$ | power the mix should have |
| $`k`$ | follows in 20 ms |

What is still louder than 0.9 after `crossfade`, `smooth` or Smart Mix is rounded off to $`0.9 + 0.08\tanh\big((\lvert y\rvert-0.9)/0.08\big)`$, with the sign it had.

### Smart Mix

Plays the next song at the tempo of this one and lays their drums on each other.

#### 1. Find the tempo

Every 10 ms, $`\ln(1 + 1000\,P)`$ is taken of the power $`P`$ below and above 150 Hz. How much both rise, added up, shows where drums hit. This curve is smoothed by (¼, ½, ¼) and compared with itself over 30 s. The beat is the time $`T`$, from 60 to 200 BPM, with the highest

```math
q\cdot\exp\left(-\frac12\log_2^2\frac{\text{BPM}}{120}\right), \qquad q = \frac{r(T)+r(2T)+r(4T)+r(8T)}{4}
```

| Symbol | Meaning |
|---|---|
| $`T`$ | time between two beats |
| $`q`$ | confidence: how clear the beat is, at most 1 |
| $`r(T)`$ | how alike the curve is to itself $`T`$ later (autocorrelation) |
| BPM | the tempo that $`T`$ stands for; those near 120 are preferred |

A dotted rhythm repeats after ¾ of a beat too. But twice that is 1½ beats, which falls between two beats, so $`r(2T)`$ is lower. With a confidence under 0.2 there is no plan, and `smooth` is the better choice. The peaks at $`2T`$, $`4T`$ and $`8T`$ then measure $`T`$ more finely.

#### 2. Find the first beat of the bar

Each of the four beats gets points, over up to a minute. Bass and a change of the sound speak for the first beat, a snare against it:

```math
d(i) = l_i + 0.25\,(h_{i+1}+h_{i+3}-h_i-h_{i+2}) + 3\,c_i
```

| Symbol | Meaning |
|---|---|
| $`d`$ | points of the beat |
| $`i`$ | which of the four beats |
| $`l`$ | how hard the bass hits there |
| $`h`$ | how hard everything above it hits |
| $`c`$ | how much the sound changes there |

Each of $`l`$, $`h`$ and $`c`$ is divided by its mean over the four beats, minus 1. After the fourth beat the first follows.

#### 3. Plan the overlap

The next song is played at the speed

```math
v = 2^{o}\,\frac{\text{BPM}_1}{\text{BPM}_2}
```

| Symbol | Meaning |
|---|---|
| $`\text{BPM}_1,\ \text{BPM}_2`$ | tempo of this song and of the next |
| $`o`$ | the nearest whole number to $`\log_2(\text{BPM}_2/\text{BPM}_1)`$, so that half and double time count as equal |

If $`v`$ is more than 6 % from 1, the songs are too far apart. Otherwise they overlap for 16 beats, from the beat $`i`$ of this song and $`j`$ of the next that have the most points:

```math
d_1(i) + d_2(j) + 4\sum_{b=0}^{3}\Big(l_1(i+b)\;l_2(j+b) + h_1(i+b)\;h_2(j+b)\Big)
```

The index 1 is this song and 2 the next; $`d`$, $`l`$ and $`h`$ are those of step 2. The sum grows when the drums of a bar fall together. At half or double tempo the beats of the two bars do not correspond, and both start at the first.

The next song is brought to the loudness of this one, measured by ITU-R BS.1770 (gated, in LUFS) over the last 30 s that `TrackAnalyzer` was given of each. This changes it by at most 6 dB, and over the second half it goes back to its own level.

#### 4. Mix

Linkwitz-Riley crossovers at 150 Hz and 4 kHz make three bands, and each is mixed like `smooth` with a $`k`$ of its own. Two bass lines that agree do not turn down the voices. For 20 ms at both ends this fades from and to a plain `crossfade`, as the crossovers turn the phase.

The last 2048 samples at the changed tempo fade in a straight line into the song itself, which then goes on untouched.

### Small print

The formulas above say what each effect does. To get the same samples as Limare, these details count too:

| Where | Detail |
|---|---|
| Input | what is not a number becomes 0, and everything is held within ±16 |
| Overlapping frames | are scaled so that their windows add up to 1 |
| Limiter | starts with a gain of 1; an $`h`$ above 0.99999 becomes 1, and each sample is held within ±0.98 at the end |
| `trebleboost`, `clarity` | $`G`$ sets new filter coefficients every 32 samples |
| `vocalboost` | the levels are looked at every 64 samples |
| `clarity` | $`G`$ is updated once per frame, so $`k = e^{-512/(F_s\,\tau)}`$ |
| `trebleboost`, `vocalboost` | $`10^{-12}`$ is added to each power; in `clarity` it is $`10^{-9}`$ |
| `denoise`, minimum | taken in 8 parts of 94 frames, after the first 30; silent frames are not counted, and $`\lambda`$ changes at the end of a part |
| `denoise`, bands | begin at frequency 1, and each ends at 1.26 times its begin, rounded down |
| `denoise`, gain | 1 where the sound is 60 dB or more above the noise; $`g_{\text{last}}`$ is taken before the limit of 18 dB, and $`\gamma`$ is at least 0.001 |
| `16d` | both ears hear the moving sources 2 samples later |
| Rooms, drift | the length is calculated every 16 samples, and read with the cubic |
| Rooms, drift "4, 5" | lines 0, 4, 8 and 12, by 5 samples |
| `plate` | the output is the sum of the 14 published taps times 0.6, or times 0.45 where a tap lies inside an all-pass |
| Stretching | a drum is looked for in each band, over its next step of the source (at least 64 samples) and the quarter frame before; not again within 3 frames |
| `crossfade`, `smooth`, Smart Mix | $`u = (n + 0.5)/N`$ for the sample $`n`$ of $`N`$ |
| `smooth`, Smart Mix | $`10^{-9}`$ is added above and below the fraction bar |

## Development

```sh
cargo test
```

```sh
cargo run --release --example bench
```

The benchmark prints the load of each effect on your computer. Most tests compare an effect with its formula or with a signal whose result is known; one checks that processing does not allocate.

Before 1.0 a minor version may change the API.

## Credits

Developed by [Herzchens](https://github.com/Herzchens). The ideas behind it are from:

- Robert Bristow-Johnson, *Audio EQ Cookbook*.
- R. S. Woodworth, *Experimental Psychology* (1938), and C. P. Brown and R. O. Duda, *A Structural Model for Binaural Sound Synthesis* (1998), for the head.
- Bill Gardner and Keith Martin, MIT Media Lab, *HRTF Measurements of a KEMAR Dummy-Head Microphone* (1994). `surround` contains their data; the terms are in [data/NOTICE](data/NOTICE).
- J.-M. Jot and A. Chaigne, *Digital Delay Networks for Designing Artificial Reverberators* (1991), and Geraint Luff, *Let's Write a Reverb*, for the structure of the rooms.
- J. Dattorro, *Effect Design, Part 1* (1997), for the plate.
- V. Välimäki, J. Parker and J. S. Abel, *Parametric Spring Reverberation Effect* (2010).
- P. J. Wolfe and S. J. Godsill, *Efficient Alternatives to the Ephraim and Malah Suppression Rule for Audio Signal Enhancement* (2003), and R. Martin, *Noise Power Spectral Density Estimation Based on Optimal Smoothing and Minimum Statistics* (2001).
- J. Laroche and M. Dolson, *Improved Phase Vocoder Time-Scale Modification of Audio* (1999).
- [FFmpeg](https://ffmpeg.org/), whose filters `8d` imitates, and [RealFFT](https://github.com/HEnquist/realfft), which does the transforms.

## License

Licensed under the [Mozilla Public License 2.0](LICENSE). You can use Limare in any program, also a closed one. If you change its files and distribute the result, publish those files under the same license. Contributions are accepted under the same terms. The KEMAR data has [its own terms](data/NOTICE), which ask you to name its authors.

⭐ If Limare is useful to you, [give it a star](https://github.com/Herzchens/limare): it helps others find it.
