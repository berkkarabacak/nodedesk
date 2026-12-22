import { chromium } from 'playwright'
import assert from 'node:assert/strict'
const browser = await chromium.launch({channel:'chrome'})
try {
 for (const width of [720,860]) {
  for (const signedIn of [false,true]) {
    const page = await browser.newPage({viewport:{width,height:560}, userAgent:'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36'})
    const errors = []
    page.on('pageerror',e=>errors.push(e.message))
    await page.addInitScript(signedIn=>{
      const peer = { name:'My laptop', address:'100.64.1.2', id:'laptop', online:true, paired:false }
      const account = {state:signedIn?'Running':'Missing',email:'test@example.com',localId:'node',managedHost:false,hosting:false,running:false,active:null,devices:signedIn?[peer]:[]}
      window.calls = []
      window.__TAURI_INTERNALS__ = { invoke: async (name,args) => {
        switch(name) {
          case 'get_app_info':return {hostName:'My workstation',onboarded:false}
          case 'get_settings':return {}
          case 'personal_status':return account
          case 'sharing_status':return {phase:'idle',cable:false}
          default: window.calls.push([name,args])
        }
      }}
    },signedIn)
    const button = name=>page.getByRole('button',{name,exact:true})
    const fits = async()=>assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth+1))
    await page.goto('http://127.0.0.1:3162/')
    if(signedIn){
      await page.getByText('My laptop',{exact:true}).first().waitFor()
      await button('Windows Remote Desktop').click()
      await page.getByLabel('Remote Desktop computer').selectOption('laptop')
    }else{
      await page.getByText('Install Tailscale & sign in',{exact:true}).waitFor()
      await page.getByLabel('PC name or private IP').fill('192.168.1.55')
    }
    await page.getByLabel('Use my microphone').check()
    await page.getByLabel('Share clipboard').check()
    await fits()
    await button('Open Remote Desktop').click()
    await page.getByText(/Remote Desktop opened/).waitFor()
    assert(!await page.getByLabel('Use my microphone').isChecked())
    assert(!await page.getByLabel('Share clipboard').isChecked())
    const calls = await page.evaluate(()=>window.calls)
    assert.deepEqual(calls,[['rdp_connect',{target:signedIn?{kind:'personal',value:'laptop'}:{kind:'direct',value:'192.168.1.55'},microphone:true,clipboard:true}]])
    await fits()
    assert.deepEqual(errors,[])
    console.log('Verified',signedIn?'account':'no account','launch with no dependency setup at',width)
    await page.close()
  }
 }
} finally { await browser.close() }
