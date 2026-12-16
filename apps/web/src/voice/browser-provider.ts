import type { RecognitionHandlers, RecognitionOptions, RecognitionSession, SpeechToTextProvider, SpeechSynthesisHandlers, SpeechSynthesisOptions, SpeechPlayback, TextToSpeechProvider, VoiceProvider } from "./types.js";
type RecognitionResultItemLike={isFinal:boolean;0?:{transcript?:string}};
type RecognitionEventLike={resultIndex:number;results:ArrayLike<RecognitionResultItemLike>};
type RecognitionLike={lang:string;continuous:boolean;interimResults:boolean;onresult:((event:RecognitionEventLike)=>void)|null;onerror:((event:{error:string})=>void)|null;onend:(()=>void)|null;start():void;stop():void;abort():void};
type RecognitionConstructor=new()=>RecognitionLike;
type SpeechWindow=Window&{SpeechRecognition?:RecognitionConstructor;webkitSpeechRecognition?:RecognitionConstructor};
function getRecognitionConstructor():RecognitionConstructor|undefined{
 if(typeof window==="undefined")return undefined;
 const speechWindow=window as SpeechWindow;
 return speechWindow.SpeechRecognition??speechWindow.webkitSpeechRecognition;
}
class BrowserSpeechToText implements SpeechToTextProvider {
 readonly id="browser-speech-recognition";
 readonly label="Browser speech recognition";
 isSupported(){return Boolean(getRecognitionConstructor());}
 start(options:RecognitionOptions,handlers:RecognitionHandlers):RecognitionSession{
  const Constructor=getRecognitionConstructor();
  if(!Constructor)throw new Error("Speech recognition is not supported in this browser or desktop WebView.");
  const recognition=new Constructor();
  recognition.lang=options.language; recognition.continuous=options.continuous; recognition.interimResults=options.interimResults;
  recognition.onresult=(event)=>{
   let finalText=""; let interimText="";
   for(let i=event.resultIndex;i<event.results.length;i++){
    const item=event.results[i]; const transcript=item?.[0]?.transcript?.trim()??"";
    if(!transcript)continue;
    if(item?.isFinal)finalText+=(finalText?" ":"")+transcript;
    else interimText+=(interimText?" ":"")+transcript;
   }
   handlers.onResult({finalText,interimText});
  };
  recognition.onerror=(event)=>handlers.onError(event.error||"unknown");
  recognition.onend=handlers.onEnd;
  recognition.start();
  return {stop:()=>recognition.stop(),abort:()=>recognition.abort()};
 }
}
class BrowserTextToSpeech implements TextToSpeechProvider {
 readonly id="browser-speech-synthesis"; readonly label="Installed system voices";
 isSupported(){return typeof window!=="undefined"&&"speechSynthesis" in window&&typeof SpeechSynthesisUtterance!=="undefined";}
 getVoices(){return this.isSupported()?window.speechSynthesis.getVoices():[];}
 subscribeVoices(listener:(voices:SpeechSynthesisVoice[])=>void){
  if(!this.isSupported())return ()=>undefined;
  const synthesis=window.speechSynthesis; const update=()=>listener(synthesis.getVoices());
  update(); synthesis.addEventListener("voiceschanged",update);
  return ()=>synthesis.removeEventListener("voiceschanged",update);
 }
 speak(text:string,options:SpeechSynthesisOptions,handlers:SpeechSynthesisHandlers):SpeechPlayback|null{
  if(!this.isSupported()||!text.trim())return null;
  const synthesis=window.speechSynthesis; const utterance=new SpeechSynthesisUtterance(text.trim());
  const voices=synthesis.getVoices();
  const selected=voices.find(v=>v.name===options.voiceName)??voices.find(v=>v.lang.toLowerCase()===options.language.toLowerCase())??voices.find(v=>v.lang.toLowerCase().startsWith(options.language.slice(0,2).toLowerCase()));
  if(selected)utterance.voice=selected;
  utterance.lang=selected?.lang??options.language; utterance.rate=options.rate;
  utterance.onstart=handlers.onStart; utterance.onend=handlers.onEnd;
  utterance.onerror=event=>handlers.onError(event.error||"speech-synthesis-error");
  synthesis.cancel(); synthesis.speak(utterance);
  return {cancel:()=>synthesis.cancel()};
 }
 cancel(){if(this.isSupported())window.speechSynthesis.cancel();}
}
export function createBrowserVoiceProvider():VoiceProvider{
 return {id:"browser",label:"Browser and system speech",stt:new BrowserSpeechToText(),tts:new BrowserTextToSpeech()};
}
