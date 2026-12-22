mod wire;
mod audio;
unsafe extern "C" {
    fn set_fault(code:u32);
    fn generate_frame();
    fn audio_verified()->u32;
    fn audio_resets()->u32;
    fn audio_closes()->u32;
}
#[tokio::test]
async fn simulated_devices_and_encrypted_connection(){
    use wire::{Data, Features, Channel};
    use tokio::sync::mpsc;
    use std::time::Duration;
    // The test links a synthetic WinMM implementation on Linux. No actual
    // audio devices, drivers, desktop capture or private network are needed.
    unsafe { set_fault(1); }
    assert!(audio::Capture::start().is_err());
    unsafe { set_fault(2); }
    assert!(audio::available());
    assert!(audio::Playback::start().is_err(), "opened endpoint was renamed to Speakers");
    unsafe { set_fault(0); }
    let f = Features { clipboard:true, microphone:true };
    let (mut a,mut b) = tokio::io::duplex(8192);
    let (a1,b1)=tokio::join!(Channel::negotiate(&mut a, Some(f)), Channel::negotiate(&mut b, None));
    let (a1,b1)=(a1.unwrap(),b1.unwrap());
    assert_eq!(a1.code,b1.code);
    let b2=b1.approved(&mut b).await.unwrap();
    let a2=a1.approved(&mut a).await.unwrap();
    let (at,ar)=mpsc::channel(16);
    let (bt,br)=mpsc::channel(16);
    let (ot,mut or)=mpsc::channel(16);
    let (it,mut ir)=mpsc::channel(16);
    let client=tokio::spawn(a2.pump(a,ar,ot));
    let host=tokio::spawn(b2.pump(b,br,it));
    {
        let mut mic=audio::Capture::start().unwrap();
        let mut playback=audio::Playback::start().unwrap();
        for n in 0..150 {
            assert!(mic.poll().unwrap().is_none());
            unsafe { generate_frame(); }
            at.send(Data::Voice(mic.poll().unwrap().unwrap())).await.unwrap();
            if n%25==0 {
                bt.send(Data::Text("İstanbul".into())).await.unwrap();
                assert!(matches!(or.recv().await, Some(Data::Text(s)) if s=="İstanbul"));
            }
            if let Some(Data::Voice(frame))=tokio::time::timeout(Duration::from_secs(2),ir.recv()).await.unwrap() {
                playback.play(&frame).unwrap();
            } else {panic!("expected voice");}
        }
        assert_eq!(unsafe {audio_verified()},150);
    }
    drop(at);
    assert!(client.await.unwrap().is_err());
    assert!(host.await.unwrap().is_err());
    assert_eq!(unsafe {audio_resets()},3);
    assert_eq!(unsafe {audio_closes()},3);
}
