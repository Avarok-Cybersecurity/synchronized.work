import type { ReactNode } from 'react';
import { Icon } from './Icon';

/** A visor and a body on one colour; the eyes and what is on the head differ. */
function Robot({ id, from, to, hat, eyes }: { id: string; from: string; to: string; hat: ReactNode; eyes: ReactNode }) {
  return (
    <>
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={from} />
          <stop offset="1" stopColor={to} />
        </linearGradient>
      </defs>
      <rect width="100" height="100" fill={`url(#${id})`} />
      <circle cx="82" cy="14" r="30" fill="#fff" fillOpacity=".16" />
      {hat}
      <rect x="20" y="28" width="60" height="50" rx="20" fill="#fff" fillOpacity=".92" />
      <rect x="26" y="40" width="48" height="28" rx="14" fill="#1b1533" />
      {eyes}
      <rect x="42" y="84" width="16" height="16" fill="#fff" fillOpacity=".5" />
    </>
  );
}

const PICTURES = {
  dome: (
    <Robot id="bot-dome" from="#ffb27a" to="#e8643c"
      hat={<><path d="M50 24v-9" stroke="#fff" strokeWidth="4" strokeLinecap="round" /><circle cx="50" cy="12" r="5" fill="#fff" /></>}
      eyes={<g fill="#fff"><circle cx="38" cy="54" r="6" /><circle cx="62" cy="54" r="6" /></g>} />
  ),
  ears: (
    <Robot id="bot-ears" from="#9fb6ff" to="#3d57c9"
      hat={<g fill="#fff" fillOpacity=".85"><rect x="12" y="44" width="8" height="20" rx="4" /><rect x="80" y="44" width="8" height="20" rx="4" /></g>}
      eyes={<path d="M31 57q7-10 14 0M55 57q7-10 14 0" fill="none" stroke="#fff" strokeWidth="5" strokeLinecap="round" />} />
  ),
  hills: (
    <>
      <rect width="100" height="100" fill="#ffd9a8" />
      <circle cx="68" cy="38" r="16" fill="#fff3d6" />
      <path d="M0 70l22-24 18 16 20-26 40 40v24H0z" fill="#e58a5b" />
      <path d="M0 84l30-18 26 14 44-20v40H0z" fill="#a8483e" />
    </>
  ),
} satisfies Record<string, ReactNode>;

export type BotPictureName = keyof typeof PICTURES;

/** A bot's picture with the site's own mark in its cut corner, which no picture can cover. */
export function BotPicture({ name }: { name: BotPictureName }) {
  return (
    <span className="botpic">
      <svg className="botpic-art" viewBox="0 0 100 100" aria-hidden="true">
        {PICTURES[name]}
      </svg>
      <span className="botmark">
        <Icon name="bot" />
      </span>
      <span className="sr-only">Bot. </span>
    </span>
  );
}
