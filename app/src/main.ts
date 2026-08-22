import './lib/design/fonts.css';
import './lib/design/tokens.css';
import './lib/design/base.css';
import './lib/design/materials.css';
import './lib/design/fields.css';
import './lib/design/depth.css';
import './lib/design/light.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { installTabOrder } from './lib/design/keyboard';
import { paintRanges } from './lib/design/range';
import { applyTheme } from './lib/design/theme.svelte';

applyTheme();
installTabOrder();
paintRanges(document.documentElement);
const target = document.getElementById('app');
if (!target) throw new Error('missing #app');

export default mount(App, { target });
