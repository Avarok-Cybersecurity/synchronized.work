import { useRef, useState } from 'react';
import { Icon } from '../look/Icon';

const WORDS = { ready: 'Copy', copied: 'Copied', refused: 'Selected' } as const;
const SAID = { copied: 'The line is copied.', refused: 'The line is selected: copy it yourself.' } as const;
const SHOWN_MS = 2500;

/** A command and a button that copies it; where the browser refuses, the command is selected. */
export function CopyLine({ line }: { line: string }) {
  const code = useRef<HTMLElement>(null);
  const [state, setState] = useState<keyof typeof WORDS>('ready');
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(line);
      setState('copied');
    } catch {
      if (code.current) getSelection()?.selectAllChildren(code.current);
      setState('refused');
    }
    setTimeout(() => setState('ready'), SHOWN_MS);
  };
  return (
    <div className="copyline glass glass-strong">
      <code ref={code}>{line}</code>
      <button type="button" className="btn btn-primary needs-script" onClick={copy}>
        <Icon name="copy" />
        {WORDS[state]}
      </button>
      <span role="status" className="sr-only">
        {state === 'ready' ? '' : SAID[state]}
      </span>
    </div>
  );
}
