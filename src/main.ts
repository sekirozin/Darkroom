import './app.css';
import { mount } from 'svelte';
import Menu from './Menu.svelte';
import Settings from './Settings.svelte';

const target = document.getElementById('app')!;
const settings = new URLSearchParams(location.search).get('view') === 'settings';

document.documentElement.classList.toggle('settings', settings);
window.addEventListener('contextmenu', (event) => event.preventDefault());
mount(settings ? Settings : Menu, { target });
