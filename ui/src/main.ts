import { mount } from 'svelte';
import './lib/theme/base.css';
import './screens';
import App from './App.svelte';
import ProbePage from './lib/keyboard/ProbePage.svelte';

const target = document.getElementById('app');
if (!target) throw new Error('#app not found');

// ?probe=1 shows the key-probe page (plan §5, risk R2) instead of the app.
const probe = new URLSearchParams(location.search).has('probe');
export default mount(probe ? ProbePage : App, { target });
