import type { Action } from 'svelte/action';

const TIP_ID = 'app-tooltip';
const HOVER_DELAY_MS = 250;
const GAP_PX = 8;
const EDGE_PX = 8;

let shared: HTMLDivElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let owner: HTMLElement | null = null;
let described: HTMLElement | null = null;

// One tooltip element for the whole window: only one explanation is visible at a time.
function element(): HTMLDivElement {
  if (!shared) {
    shared = document.createElement('div');
    shared.id = TIP_ID;
    shared.className = 'tooltip';
    shared.setAttribute('role', 'tooltip');
    document.body.append(shared);
  }
  return shared;
}

function place(anchor: HTMLElement, tip: HTMLDivElement) {
  const box = anchor.getBoundingClientRect();
  const width = tip.offsetWidth;
  const height = tip.offsetHeight;
  const left = Math.min(
    Math.max(EDGE_PX, box.left + box.width / 2 - width / 2),
    window.innerWidth - width - EDGE_PX,
  );
  // Above the element when there is room, otherwise below it.
  const above = box.top - height - GAP_PX >= EDGE_PX;
  const top = above ? box.top - height - GAP_PX : box.bottom + GAP_PX;
  tip.style.setProperty('left', `${left}px`);
  tip.style.setProperty('top', `${top}px`);
}

function show(anchor: HTMLElement, text: string, focused: HTMLElement = anchor) {
  const tip = element();
  described?.removeAttribute('aria-describedby');
  owner = anchor;
  described = focused;
  tip.textContent = text;
  tip.classList.add('open');
  place(anchor, tip);
  focused.setAttribute('aria-describedby', TIP_ID);
}

function hide(anchor: HTMLElement) {
  clearTimeout(timer);
  if (owner !== anchor) {
    return;
  }
  owner = null;
  shared?.classList.remove('open');
  described?.removeAttribute('aria-describedby');
  described = null;
}

/** An explanation that shows on hover and on keyboard focus; empty text shows nothing. */
export const tip: Action<HTMLElement, string | null | undefined> = (node, initial) => {
  let text = initial ?? '';
  // Marks the element so it looks explainable before anyone hovers it.
  node.classList.toggle('has-tip', text !== '');
  const later = () => {
    clearTimeout(timer);
    if (text) {
      timer = setTimeout(() => show(node, text), HOVER_DELAY_MS);
    }
  };
  // Focus inside counts too, so a label wrapping a hidden radio button explains itself.
  const now = (event: FocusEvent) => {
    clearTimeout(timer);
    if (text && event.target instanceof HTMLElement && event.target.matches(':focus-visible')) {
      show(node, text, event.target);
    }
  };
  const press = () => {
    if (node.dataset.tipSticky === undefined) {
      hide(node);
    } else if (text) {
      show(node, text);
    }
  };
  const away = () => hide(node);
  const escape = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      hide(node);
    }
  };
  node.addEventListener('pointerenter', later);
  node.addEventListener('pointerleave', away);
  node.addEventListener('focusin', now);
  node.addEventListener('focusout', away);
  node.addEventListener('pointerdown', press);
  node.addEventListener('keydown', escape);
  return {
    update(next) {
      text = next ?? '';
      node.classList.toggle('has-tip', text !== '');
      if (owner === node) {
        if (text) {
          show(node, text);
        } else {
          hide(node);
        }
      }
    },
    destroy() {
      hide(node);
      node.removeEventListener('pointerenter', later);
      node.removeEventListener('pointerleave', away);
      node.removeEventListener('focusin', now);
      node.removeEventListener('focusout', away);
      node.removeEventListener('pointerdown', press);
      node.removeEventListener('keydown', escape);
    },
  };
};
