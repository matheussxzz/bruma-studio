import test from 'node:test'
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

// Com um <style> aqui, o Tauri troca o 'unsafe-inline' por nonce e a tela de geração (srcdoc) fica sem estilo, branca.
test('index.html não tem estilo embutido',()=>assert.doesNotMatch(readFileSync(new URL('../index.html',import.meta.url),'utf8'),/<style/))
