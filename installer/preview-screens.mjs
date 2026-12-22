import { chromium } from 'playwright'
import assert from 'node:assert/strict'
const browser = await chromium.launch({channel:'chrome'})
try {
 for (const width of [720,860]) {
  for (const controller of [false, true]) {
    const page = await browser.newPage({viewport:{width,height:600}, userAgent:'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36'})
    const errors = []
    page.on('pageerror',e=>errors.push(e.message))
    await page.addInitScript(controller=>{
      const peer = { name:'My laptop', address:'100.64.1.2', id:'laptop', online:true, paired:controller }
      const account = {state:'Running',email:'test@example.com',localId:'node',managedHost:!controller,hosting:!controller,running:true,active:controller ? peer.address : null,devices:[peer]}
      const idle = {phase:'idle',code:'',controller,session:'',peer:peer.name,microphone:false,clipboard:false,cable:true,message:''}
      let current = idle
      window.__TAURI_INTERNALS__ = { invoke: async (name,args) => {
        switch(name) {
          case 'get_app_info':return {hostName:'My workstation',onboarded:false}
          case 'get_settings':return {}
          case 'headless_status':return {displayCount:1}
          case 'personal_status':return account
          case 'sharing_status':return current
          case 'sharing_offer':case 'sharing_join':
            current = {...idle,phase:controller?'waiting':'review',code:'123456',session:'test',microphone:true,clipboard:true}
            break
          case 'sharing_approve':current={...current,phase:'active'};break
          case 'sharing_stop':current=idle;break
        }
      }}
    },controller)
    const button = name=>page.getByRole('button',{name,exact:true})
    const fits = async()=>assert(await page.evaluate(()=>document.documentElement.scrollWidth <= innerWidth+1))
    await page.goto('http://127.0.0.1:3162/')
    if(controller){
      await page.getByLabel('Sync text both ways').check()
      await page.getByLabel('Send my microphone').check()
      await fits()
      await button('Start sharing').click()
    }else{
      await page.getByLabel('Requesting computer').selectOption('laptop')
      await fits()
      await button('Review request').click()
    }
    await page.getByText('123456',{exact:true}).waitFor()
    await fits()
    if(controller){
      await button('Cancel').click()
      await button('Start sharing').waitFor()
      assert(await button('Start sharing').isDisabled())
    }else{
      assert(await button('Allow').isDisabled())
      await page.getByLabel('The six digits match on both PCs').check()
      await button('Allow').click()
      await button('Stop sharing').click()
      await button('Review request').waitFor()
    }
    assert.deepEqual(errors,[])
    console.log('Verified',controller?'controller':'host','at',width)
    await page.close()
  }
 }
} finally { await browser.close() }
