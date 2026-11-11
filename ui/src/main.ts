import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';
// Applies the saved theme before the first paint.
import './lib/stores/appearance.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('#app element is missing');
}

export default mount(App, { target });
