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

- [Notation](#notation) · [Order](#order-of-the-chain) · [Filters](#filters) · [Limiter](#limiter)
- [Enhanced](#enhanced) · [Stereo](#stereo) · [Spatial](#spatial) · [Reverb](#reverb) · [Speed and pitch](#speed-and-pitch) · [Transitions](#transitions) · [Smart Mix](#smart-mix)

### Notation

$`F_s = 48000`$ Hz. $`L, R`$ are the channels, $`M = (L+R)/2`$ is the middle and $`S = (L-R)/2`$ the sides, so $`L = M + S`$ and $`R = M - S`$. $`\mathrm{clamp}_{01}(x)`$ limits $`x`$ to 0 to 1. "Trim" is a fixed gain that leaves headroom. A value that follows another with the time constant $`\tau`$ is smoothed by

```math
y[n] = a\,y[n-1] + (1-a)\,x[n], \qquad a(\tau) = e^{-1/(F_s\tau)}
```

Where a rise and a fall have different times, they are written as attack / release.

### Order of the chain

speed and pitch → `denoise` → `lofi` → enhanced → stereo → spatial → reverb → `8d`, `16d` → volume → limiter

Noise is told from music before anything is lifted. `8d` and `16d` come after a reverb, because a room behind them would fill the side they have just left. Without an effect the chain is empty and the output is the input, bit for bit.

When the effects change, the new chain is first fed the last half second of the source, and then faded in over 40 ms with $`g(u) = (1-\cos \pi u)/2`$. Both chains play the same moment of the source meanwhile.

### Filters

Second-order filters are those of the [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) by Robert Bristow-Johnson, in transposed direct form II with 64-bit state. With $`\omega = 2\pi f_0/F_s`$, $`A = 10^{G/40}`$ and $`\alpha = \sin\omega/(2Q)`$:

| Filter | $`b_0,\ b_1,\ b_2`$ | $`a_0,\ a_1,\ a_2`$ |
|---|---|---|
| Low-pass | $`\frac{1-\cos\omega}{2},\ 1-\cos\omega,\ \frac{1-\cos\omega}{2}`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| High-pass | $`\frac{1+\cos\omega}{2},\ -(1+\cos\omega),\ \frac{1+\cos\omega}{2}`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| Band-pass | $`\alpha,\ 0,\ -\alpha`$ | $`1+\alpha,\ -2\cos\omega,\ 1-\alpha`$ |
| Peak | $`1+\alpha A,\ -2\cos\omega,\ 1-\alpha A`$ | $`1+\alpha/A,\ -2\cos\omega,\ 1-\alpha/A`$ |

A band-pass from $`f_1`$ to $`f_2`$ has $`f_0 = \sqrt{f_1 f_2}`$ and $`Q = f_0/(f_2-f_1)`$. A low shelf has the slope $`\sigma`$ instead of $`Q`$, $`\alpha = \frac{\sin\omega}{2}\sqrt{(A+1/A)(1/\sigma-1)+2}`$ and $`\beta = 2\sqrt{A}\,\alpha`$:

```math
\begin{aligned}
b_0 &= A\,[(A+1)-(A-1)\cos\omega+\beta] & a_0 &= (A+1)+(A-1)\cos\omega+\beta\\
b_1 &= 2A\,[(A-1)-(A+1)\cos\omega] & a_1 &= -2\,[(A-1)+(A+1)\cos\omega]\\
b_2 &= A\,[(A+1)-(A-1)\cos\omega-\beta] & a_2 &= (A+1)+(A-1)\cos\omega-\beta
\end{aligned}
```

A high shelf is the same with $`-\cos\omega`$ for $`\cos\omega`$ and the signs of $`b_1`$ and $`a_1`$ turned. Filters without a $`Q`$ in the tables below are Butterworth, $`Q = 1/\sqrt2`$.

First-order sections:

```math
\begin{aligned}
\text{low-pass:}\quad & y[n] = (1-p)\,x[n] + p\,y[n-1], & p &= e^{-2\pi f_c/F_s}\\
\text{DC blocker:}\quad & H(z) = \frac{1-z^{-1}}{1-p\,z^{-1}}\\
\text{shelf:}\quad & H(z) = \frac{(g_H K + g_L w) + (g_L w - g_H K)z^{-1}}{(K + w) + (w - K)z^{-1}}, & K &= 2F_s,\ w = 2F_s\tan(\pi f_c/F_s)
\end{aligned}
```

The shelf has the gain $`g_L`$ at 0 Hz and $`g_H`$ at 24 kHz.

**All-pass** of $`d`$ samples: $`A_{d,a}(z) = \dfrac{a + z^{-d}}{1 + a z^{-d}}`$.

**Delay between two samples**, for $`\mu`$ from 0 to 1, by a cubic through four of them:

```math
h_{-1} = -\tfrac{\mu(\mu-1)(\mu-2)}{6},\quad h_0 = \tfrac{(\mu+1)(\mu-1)(\mu-2)}{2},\quad h_1 = -\tfrac{(\mu+1)\mu(\mu-2)}{2},\quad h_2 = \tfrac{(\mu+1)\mu(\mu-1)}{6}
```

### Limiter

Ends every chain that is not empty, 63 samples (1.3 ms) late. With the ceiling $`c = 0.98`$ and $`N = 64`$:

```math
\begin{aligned}
r[n] &= \min\left(1,\ \frac{c}{\max(\lvert L[n]\rvert, \lvert R[n]\rvert)}\right), \qquad m[n] = \min_{0\le k \lt N} r[n-k]\\
h[n] &= \begin{cases} m[n] & m[n] \lt h[n-1]\\ m[n] + a(80\,\text{ms})\,(h[n-1]-m[n]) & \text{otherwise}\end{cases}\\
y[n] &= x[n-N+1]\cdot\frac1N\sum_{k=0}^{N-1} h[n-k]
\end{aligned}
```

Every $`h`$ in the mean is at most the gain that the delayed sample needs, so the ceiling holds without clipping, and the gain is already down when the peak arrives.

### Enhanced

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

**De-esser of `trebleboost`.** $`E_b`$ is the energy from 5 to 9 kHz and $`E`$ that of everything, both over 10 ms. The gain follows in 3 / 80 ms:

```math
G = -\min\big(4,\ 0.6\,\max(0,\ 10\log_{10}(E_b/E) + 8)\big)\ \text{dB}
```

**`vocalboost`** does not separate the voice. It looks at 350 Hz to 5 kHz, where a voice is understood, with three levels in dB: $`\ell_s`$ of the middle now (5 / 80 ms), $`\ell_l`$ of the middle on average (0.4 / 3 s) and $`\ell_a`$ of the sides (20 / 200 ms). Quiet syllables come up, pauses do not, and the sides give way where the middle leads:

```math
\begin{aligned}
f &= \mathrm{clamp}_{01}\big((20 - (\ell_l-\ell_s))/6\big)\\
G_M &= f\cdot\min\big(4,\ \max(0,\ (\ell_l-\ell_s)/2)\big)\ \text{dB}\\
G_S &= -6\,f\cdot\mathrm{clamp}_{01}\big((\ell_s-\ell_a+6)/12\big)\ \text{dB}
\end{aligned}
```

Only the band $`B`$ is turned up or down, $`x + (10^{G/20}-1)\,B(x)`$, and the gains glide in 20 ms. Below -60 dB both are 0.

**Moving cut of `clarity`.** $`P_l`$ is the power from 180 to 500 Hz and $`P_h`$ that from 1.5 to 4.5 kHz, in frames of 1024 samples every 512. A drum hit, seen as a rise $`\Phi`$ of the spectrum, holds the cut back. It follows in 20 / 150 ms:

```math
G = -\min\big(3,\ 0.4\max(0,\ 10\log_{10}(P_l/P_h) - 3)\big)\,e^{-2\Phi}\ \text{dB}, \qquad
\Phi = \frac{\sum_k \max(0,\ \lvert X_t[k]\rvert-\lvert X_{t-1}[k]\rvert)}{\sum_k \lvert X_{t-1}[k]\rvert}
```

**`denoise`** works in frames of 2048 samples every 512, under the square root of a Hann window before and after.

1. The power of each bin, over both channels, is smoothed with 80 ms. Its minimum over the last 8 s is what remains when nothing plays.
2. The median of these minima in bands of a third of an octave, at least 8 bins wide, times 2.2 is the noise $`\lambda`$: a minimum lies below the mean by that factor. Held notes do not move a median.
3. $`\lambda`$ is at most 17 dB below the loudest the band has been, which is forgotten with 20 s, unless it is under -42 dBFS. Between the bands it is interpolated.
4. With $`\gamma = \lvert X\rvert^2/\lambda`$ and the gain $`g_{t-1}`$ of the last frame, each bin gets the gain of Wolfe and Godsill:

```math
\begin{aligned}
\xi &= \max\big(0.003,\ 0.96\,g_{t-1}^2\gamma_{t-1} + 0.04\max(0,\gamma-1)\big)\\
g &= \min\left(1,\ \frac{\xi + \sqrt{\xi^2 + (1+\xi)\,\xi/\gamma}}{2(1+\xi)}\right), \qquad \text{applied as } \max(g,\ -18\,\text{dB})
\end{aligned}
```

**`lofi`** is a worn tape, both channels on one transport:

1. Wow and flutter: a delay of $`48 + F_s\,(0.0006\sin 2\pi 0.6t + 0.00004\sin 2\pi 7.3t)`$ samples.
2. Band limits: high-pass at 90 Hz, fourth-order Butterworth low-pass at 7.6 kHz ($`Q`$ 0.541 and 1.307).
3. Saturation with $`d = 1.6`$ and $`b = 0.12`$, at twice the sample rate through 33-tap Kaiser filters ($`\beta = 7`$). Its slope at 0 is 1, and $`b`$ makes it asymmetric like a tape:

```math
f(x) = \frac{\tanh(d(x+b)) - \tanh(db)}{d\,(1-\tanh^2(db))}
```

4. DC blocker at 10 Hz and a gain of 1.3.
5. 12 bits with triangular dither $`\eta = u_1 - u_2`$: $`\ y = \mathrm{round}(2^{11}x + \eta)/2^{11}`$.
6. Noise from 300 Hz to 6 kHz at -60 dBFS.

### Stereo

| Effect | What it does |
|---|---|
| `mono` | $`L' = R' = M`$ |
| `swap` | $`L' = R,\ R' = L`$ |
| `narrower` | $`S' = S/2`$ |
| `left`, `right` | the pan below at $`p = \mp 0.6`$ |
| `widener` | $`S' = \text{high shelf}_{300\,\text{Hz},\,+6\,\text{dB},\,\sigma\,0.8}(S) + 0.32\,D(M)`$, trim -1.5 dB |
| `enhancer` | $`S' = S + w\,(E(S) - S) + 0.12\,D(M)`$ |

**Pan** to the position $`p`$, from -1 to 1. The far channel moves over instead of being turned down, so no instrument is lost, and what is in the middle keeps its power. To the left, with $`\theta = (1-\lvert p\rvert)\,\pi/2`$:

```math
\begin{bmatrix}L'\\R'\end{bmatrix} = \sqrt{\frac{2}{(1+\cos\theta)^2+\sin^2\theta}}\begin{bmatrix}1 & \cos\theta\\ 0 & \sin\theta\end{bmatrix}\begin{bmatrix}L\\R\end{bmatrix}
```

**Diffuse copy** $`D`$: a high-pass at 400 Hz and the all-passes $`A_{142,\,0.5}\,A_{233,\,-0.45}\,A_{379,\,0.4}`$. Added to $`S`$ it widens nearly mono music, and it cancels out when the result is played in mono.

**`enhancer`**: $`E`$ is a low shelf at 180 Hz of -3.5 dB, a high shelf at 1.2 kHz of +4.5 dB (both σ 0.8) and a peak at 3.5 kHz of +1.5 dB (Q 1). The more the channels have in common over 100 ms, the more of it is used:

```math
\rho = \frac{\overline{LR}}{\sqrt{\overline{L^2}\;\overline{R^2}}}, \qquad w = 0.5 + 0.5\,\mathrm{clamp}_{01}\!\left(\frac{\rho+0.2}{0.7}\right)
```

### Spatial

**The head** is a ball of radius $`a = 8.75`$ cm, and sound travels at $`c = 343`$ m/s. After Woodworth, a source at the angle $`\theta`$ from the front (up to 90°, mirrored behind) reaches the far ear later by

```math
T(\theta) = \frac{a}{c}\,(\theta + \sin\theta)
```

which is 31.5 samples at the side. After Brown and Duda, the head takes treble from an ear at the angle $`\phi`$ from the source:

```math
H(s) = \frac{1+\alpha\tau s}{1+\tau s}, \qquad \tau = \frac{a}{2c}, \qquad \alpha(\phi) = 1.05 + 0.95\cos\left(\frac{\phi}{150°}\,180°\right)
```

made digital by the bilinear transform.

**`3d`** puts the sides on two virtual speakers at ±30°. The middle is left alone, because from two speakers it would reach each ear twice, which hollows out voices. With $`S_f`$ the sides after 12.5 samples and the shadow at $`\phi = 120°`$ ($`\alpha = 0.281`$):

```math
L' = M + (1.2\,S - 0.5\,S_f) + r_L, \qquad R' = M - (1.2\,S - 0.5\,S_f) + r_R
```

Trim -0.8 dB. $`r`$ are four reflections of the same channel above 250 Hz:

| | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| Left, samples | 331 | 557 | 883 | 1327 |
| Right, samples | 379 | 613 | 947 | 1409 |
| Gain | 0.26 | 0.21 | 0.16 | 0.12 |
| Low-pass | 6.5 kHz | 5.5 kHz | 4.5 kHz | 3.6 kHz |

**`8d`** is the FFmpeg chain `apulsator=hz=0.08:amount=0.85,aecho=0.8:0.88:40:0.4`, without its clipping:

```math
x'[n] = x[n]\,\big(0.575 \pm 0.425\sin 2\pi 0.08t\big), \qquad y[n] = 0.88\,\big(0.8\,x'[n] + 0.4\,x'[n-1920]\big)
```

with + on the left and - on the right.

**`autopan`** is the pan above at $`p = 0.8\sin 2\pi 0.2t`$.

**`16d`** keeps the bass where it is and moves three sources around the head:

| Source | Signal | Turns per second | Starts |
|---|---|---|---|
| Middle | $`0.95\,M_h`$ | 0.07 clockwise | in front |
| Left rest | $`\Delta_1(1.1\,S + 0.28\,M_h)`$ | 0.045 anticlockwise | left |
| Right rest | $`\Delta_2(-1.1\,S + 0.28\,M_h)`$ | 0.045 anticlockwise | right |

$`M_h`$ is $`M`$ without its low-pass at 130 Hz, which goes to both ears as it is. $`\Delta_1 = A_{142,\,0.5}\,A_{233,\,-0.45}\,A_{379,\,0.4}`$ and $`\Delta_2 = A_{167,\,-0.5}\,A_{277,\,0.45}\,A_{419,\,-0.4}`$ scatter the phases, so that the two are heard apart.

At the angle $`\theta`$ with $`s = \sin\theta`$ and $`c = \cos\theta`$, each source is made in three steps:

1. Behind the head it loses treble: $`x \leftarrow x + 0.5\max(0,-c)\,(\mathrm{LP}_{3.5\,\text{kHz}}(x) - x)`$.
2. The far ear hears it later. $`\theta/\sin\theta`$ is a smooth function of the cosine, so a parabola replaces the arc sine:

```math
T \approx 31.48\,\lvert s\rvert\,\big(1 - 0.346\,\lvert c\rvert + 0.126\,c^2\big)\ \text{samples}
```

which is within 0.35 % (0.1 samples) of Woodworth all the way round.

3. Each ear hears $`k_l\,\mathrm{LP}_{1.4\,\text{kHz}}(x) + k_h\,(x - \mathrm{LP}_{1.4\,\text{kHz}}(x))`$. For the near ear $`k_l = 1 + 0.2\lvert s\rvert`$ and $`k_h = 1 + 0.5\lvert s\rvert`$, for the far one $`k_l = 1 - 0.35\lvert s\rvert`$ and $`k_h = 1 - 0.8\lvert s\rvert`$.

Trim -1 dB, and then the room `small` with its wet level at -8 dB.

**`surround`** uses ears that were measured: the KEMAR responses of MIT at ±30° and ±110°, resampled to 48 kHz. The sides come from the front pair, $`1.15\,h_{near} - 0.6\,h_{far}`$. The rear pair plays $`\Delta_{1,2}(0.28\,M \pm 0.6\,S)`$ above 200 Hz, 15 ms later. The middle passes unchanged; the trim is -1 dB.

A dummy's ear colours everything, as if yours did not. All responses therefore go through one equaliser that undoes the near front one. Its magnitude is the inverse of the power $`P`$ averaged over a third of an octave, at most 15 dB over the level at 1 kHz, and its phase is minimal, by way of the cepstrum:

```math
E = \exp\big(\mathcal F\{\,w\cdot\mathcal F^{-1}\{-\tfrac12\ln P\}\}\big), \qquad w[n] = \begin{cases}1 & n = 0,\ N/2\\ 2 & 0 \lt n \lt N/2\\ 0 & n \gt N/2\end{cases}
```

with $`N = 4096`$. The first 512 taps are kept and run as a partitioned convolution in blocks of 256.

### Reverb

Most rooms are one engine with different numbers.

1. **Send.** Second-order high-pass and low-pass, as bass would only blur, and then the pre-delay.
2. **Diffusion** over $`T_d`$. Sixteen channels, even ones from the left and odd ones from the right, go three times through a delay of their own, a random sign and the Hadamard matrix $`H_{16}/4`$. The steps last up to $`T_d/7`$, $`2T_d/7`$ and $`4T_d/7`$, and each multiplies the number of echoes by 16, to 4096.
3. **Feedback delay network** of sixteen lines:

```math
v_i[n] = u_i[n-m_i], \qquad \mathbf u[n] = \mathbf x[n] + \tfrac14 H_{16}\,G\,\mathbf v[n]
```

$`m_i`$ is the largest prime, different each time, up to $`m_{max}\cdot 2.5^{-i/15}`$: evenly spread in ratio, as equal distances would be heard as a pitch. The matrix keeps the energy, so the decay is set by $`G`$ alone. To fall by 60 dB in $`T_{60}`$, a line of $`m`$ samples needs

```math
g(m, T_{60}) = 10^{-3m/(F_s T_{60})}
```

With $`g_l, g_m, g_h`$ for the three decay times, $`G_i`$ is $`g_m`$ times a first-order shelf from $`g_l/g_m`$ to 1 at 400 Hz and one from 1 to $`g_h/g_m`$ at 4 kHz. The output is scaled by $`\sqrt{1-\overline{g_m^2}}`$, so a long tail is not louder than a short one.

4. **Drift.** Some lines change their length, $`m_i + \delta\sin 2\pi\big((0.31+0.037\,i)\,t + i/16\big)`$, so that no resonance stands still and rings.
5. **Output.** Left and right add the sixteen lines with two orthogonal patterns of signs. The first echoes, from the diffuser, get the weight $`e`$, the single echoes of the list below their gains $`g_j`$, and all are divided by $`\sqrt{1 + e^2 + \sum g_j^2/2}`$.
6. **Mix.** With $`r = 10^{\text{wet}/10}`$, dry is $`1/\sqrt{1+r}`$ and wet $`\sqrt{r/(1+r)}`$: together as loud as the input.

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

Decay is $`T_{60}`$ below 400 Hz, in between and above 4 kHz. Drift is every how many lines and by how many samples.

Single echoes (ms, gain, position from -1 to 1, low-pass):

- `arena`: 61, 0.42, -0.7, 6.5 kHz; 83, 0.38, 0.6, 6 kHz; 127, 0.32, -0.3, 5.2 kHz; 171, 0.27, 0.8, 4.6 kHz; 239, 0.2, -0.8, 3.8 kHz
- `cave`: 97, 0.5, -0.6, 3.6 kHz; 193, 0.42, 0.7, 2.9 kHz; 311, 0.33, -0.3, 2.3 kHz; 467, 0.24, 0.4, 1.8 kHz

An echo at the position $`p`$ has the gains $`\sqrt{(1-p)/2}`$ and $`\sqrt{(1+p)/2}`$.

**`shimmer`** feeds its own tail back an octave higher with a gain of 0.5. Each round moves the sound up and out of the send, so it ends.

**`infinite`** captures for 4 s, freezes for 6 s and lets go, with 0.5 s raised cosines $`q`$ in between: $`G(q) = (1-q)\,G + q`$ and the input is turned down by $`1-q`$. At $`q = 1`$ nothing decays, because the matrix loses nothing.

**`plate`** is the plate of Dattorro with its published delays scaled from 29761 Hz. Decay 0.62, damping at 8 kHz, send from 130 Hz to 12 kHz, two lines moved by 16 samples (at 29761 Hz) once a second. $`y = 0.85\,x + 0.45\,\text{wet}`$.

**`gated`** is the same plate behind a gate on the dry signal: it opens above -30 dB (10 ms), and closes after 180 ms below -38 dB, in 5 / 60 ms raised cosines. $`y = 0.75\,x + 0.6\,g\,\text{wet}`$.

**`spring`**, after Välimäki, Parker and Abel, is one spring per channel, above 150 Hz. A Linkwitz-Riley crossover at 3.2 kHz feeds two loops, in which a chain of stretched all-passes delays some frequencies more than others. That is the chirp:

```math
H(z) = \frac{z^{-D}C(z)}{1 - g\,z^{-D}C(z)F(z)}, \qquad C(z) = \left(\frac{a+z^{-K}}{1+a z^{-K}}\right)^{M}, \qquad \tau_C(\omega) = \frac{MK(1-a^2)}{1+a^2+2a\cos K\omega}
```

| Loop | $`D`$ | $`M`$ | $`K`$ | $`a`$ | $`F`$ | $`T_{60}`$ |
|---|---|---|---|---|---|---|
| Low | 45 ms | 32 | 7 | -0.52 | low-pass 4 kHz | 2.2 s at 1 kHz |
| High | 29 ms | 18 | 1 | 0.58 | low-pass 9 kHz | 1.2 s at 5 kHz |

$`g`$ is the formula above for the whole loop, $`m = D + \tau_C + \tau_F`$ at that frequency. The right spring is 0.87 times as long. $`y = 0.85\,x + 0.32\,\text{wet}`$.

**`reverse`** is a convolution with decaying noise, played backwards: 0.75 s long, $`T_{60}`$ 0.75 s, low-pass at 7 kHz, energy 1, different in each channel. The dry sound waits for its end, so the swell leads up to it. Wet is at -4.5 dB.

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

**Resampling**, for what moves the pitch along: $`y[k] = x_c(k\,v)`$ at the speed $`v`$, read through 64 taps of a sinc under a Kaiser window with $`\beta = 9`$:

```math
h(d) = \frac{\sin \pi c d}{\pi c d}\cdot\frac{I_0\big(\beta\sqrt{1-(d/32)^2}\big)}{I_0(\beta)}, \qquad c = 0.91\,\min(1, 1/v)
```

The table has 512 positions between two samples, each scaled to a sum of 1, and is interpolated in between.

**Stretching**, for what keeps the pitch, is a phase vocoder in three bands: long frames keep the notes of a chord apart, short ones keep drums sharp.

| Band | Frame | Step |
|---|---|---|
| below 800 Hz | 4096 | 1024 |
| 800 Hz to 4 kHz | 2048 | 512 |
| above 4 kHz | 1024 | 256 |

Frames have a Hann window before and after. The bands meet over a third of an octave, with weights that add up to 1. For the output frame $`j`$ at $`t_j = jHv`$ in the source, two spectra are taken: $`X_j`$ at $`t_j`$ and $`X'_j`$ one step $`H`$ before it. How far a partial turned between them is measured, not estimated:

```math
Y_j[k] = X_j[k]\cdot\frac{Z}{\lvert Z\rvert}, \qquad Z = Y_{j-1}[p]\;\overline{X'_j[p]}
```

$`p`$ is the peak of the partial that $`k`$ belongs to, taken from the louder channel; two partials are divided at the quietest bin between them. All bins of a partial and both channels turn by the same angle, which keeps its shape and its place between the speakers.

Where the next step has more than 6 times the high-frequency power (of the difference between samples) of what came before, a drum begins, and $`Y_j = X_j`$: it keeps its attack.

**Pitch** by $`s`$ semitones: stretch to the speed $`1/p`$ with $`p = 2^{s/12}`$, then resample at $`p`$.

### Transitions

`fade-in` takes 3 s and `fade-out` 5 s, $`g(u) = (1-\cos\pi u)/2`$ on the time of the source.

`crossfade` takes 5 s at equal power, $`y = a\,x_1 + b\,x_2`$ with $`a = \cos\frac{\pi u}{2}`$ and $`b = \sin\frac{\pi u}{2}`$.

`smooth` takes 8 s. Two songs that happen to agree would get louder in the middle, so the sum is turned down by what they have in common. With the powers $`P_1, P_2`$ and the product $`P_{12}`$ over 50 ms:

```math
P_0 = a^2P_1 + b^2P_2, \qquad y = c\,(a x_1 + b x_2), \qquad c = \min\left(1, \sqrt{\frac{P_0}{P_0 + 2ab\,P_{12}}}\right)
```

$`c`$ glides in 20 ms. Above 0.9 a mix is rounded off: $`0.9 + 0.08\tanh((\lvert y\rvert-0.9)/0.08)`$.

### Smart Mix

Plays the next song at the tempo of this one and lays their drums on each other.

**Tempo.** Every 10 ms, $`\ln(1 + 1000\,P)`$ is taken of the power below and above 150 Hz. How much both rise is the onset envelope, smoothed by (¼, ½, ¼). Over 30 s, with its autocorrelation $`r`$, the beat is the period $`T`$ from 60 to 200 BPM with the highest

```math
\frac{r(T)+r(2T)+r(4T)+r(8T)}{4}\;\exp\left(-\tfrac12\log_2^2\frac{\text{BPM}}{120}\right)
```

A dotted rhythm repeats after ¾ of a beat too, but not after eight of those. The first factor is the confidence; under 0.2 there is no plan, and `smooth` is the better choice. The peaks at $`2T`$, $`4T`$ and $`8T`$ then measure $`T`$ more finely.

**First beat of the bar.** For each of the four beats, over up to a minute and relative to their mean: the bass onset $`l_k`$, the onset above it $`h_k`$, and how much the sound changes there $`\kappa_k`$. Bass and change speak for the first beat, a snare against it:

```math
d(k) = l_k + 0.25\,(h_{k+1}+h_{k+3}-h_k-h_{k+2}) + 3\,\kappa_k
```

**Plan.** The speed of the next song is $`v = 2^{o}\,\text{BPM}_1/\text{BPM}_2`$, where $`o`$ is the nearest whole $`\log_2(\text{BPM}_2/\text{BPM}_1)`$, so that half and double time count as equal. Beyond ±6 % the songs are too far apart. The overlap of 16 beats starts on the beats $`i`$ and $`j`$ with the highest

```math
d_1(i) + d_2(j) + 4\sum_{k=0}^{3}\big(l^{(1)}_{i+k}\,l^{(2)}_{j+k} + h^{(1)}_{i+k}\,h^{(2)}_{j+k}\big)
```

Loudness is matched by ITU-R BS.1770 (gated, in LUFS), by at most 6 dB, and released over the second half.

**Mix.** Linkwitz-Riley crossovers at 150 Hz and 4 kHz make three bands, and each is mixed like `smooth` with a $`c`$ of its own. Two bass lines that agree no longer turn down the voices. After the overlap the song goes on untouched at its own tempo, over a crossfade of 2048 samples.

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
