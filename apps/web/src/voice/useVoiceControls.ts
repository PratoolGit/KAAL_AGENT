import {useCallback,useEffect,useRef,useState} from "react";
import {loadVoicePreferences,saveVoicePreferences} from "./preferences.js";
import {getVoiceProviderRegistry} from "./registry.js";
import {INITIAL_VOICE_SESSION,reduceVoiceSession} from "./session-machine.js";
import type {VoiceSessionEvent} from "./session-machine.js";
import type {RecognitionSession,VoicePreferences,VoiceSessionState} from "./types.js";
export type {VoicePhase} from "./types.js";
export function useVoiceControls(onTranscript:(text:string,live:boolean)=>void,notify:(message:string)=>void){
 const provider=getVoiceProviderRegistry().get("browser");
 if(!provider)throw new Error("The default browser voice provider is not registered.");
 const [session,setSession]=useState<VoiceSessionState>(()=>({...INITIAL_VOICE_SESSION}));
 const sessionRef=useRef(session);
 const [preferences,setPreferences]=useState<VoicePreferences>(()=>loadVoicePreferences());
 const [voices,setVoices]=useState<SpeechSynthesisVoice[]>(()=>provider.tts.getVoices());
 const [interimTranscript,setInterimTranscript]=useState("");
 const recognitionRef=useRef<RecognitionSession|null>(null);
 const restartTimerRef=useRef<number|null>(null);
 const transcriptRef=useRef(onTranscript),notifyRef=useRef(notify);
 transcriptRef.current=onTranscript;notifyRef.current=notify;
 const transition=useCallback((event:VoiceSessionEvent)=>{
  const next=reduceVoiceSession(sessionRef.current,event);sessionRef.current=next;setSession(next);
 },[]);
 useEffect(()=>{setVoices(provider.tts.getVoices());return provider.tts.subscribeVoices(setVoices);},[provider]);
 useEffect(()=>{saveVoicePreferences(preferences);},[preferences]);
 const updatePreference=useCallback(<K extends keyof VoicePreferences>(key:K,value:VoicePreferences[K])=>{
  setPreferences(current=>({...current,[key]:value}));
 },[]);
 const setLanguage=useCallback((language:string)=>{
  if(!/^[a-z]{2,3}(?:-[a-z0-9]{2,8})*$/i.test(language)||language.length>35)return;
  if(recognitionRef.current){recognitionRef.current.abort();recognitionRef.current=null;}
  updatePreference("language",language);
 },[updatePreference]);
 const setVoiceName=useCallback((value:string)=>updatePreference("voiceName",value.slice(0,160)),[updatePreference]);
 const setRate=useCallback((value:number)=>{
  if(Number.isFinite(value))updatePreference("rate",Math.min(1.4,Math.max(0.7,value)));
 },[updatePreference]);
 const setAutoSpeak=useCallback((value:boolean)=>updatePreference("autoSpeak",value),[updatePreference]);
 const clearRestartTimer=useCallback(()=>{
  if(restartTimerRef.current!==null){window.clearTimeout(restartTimerRef.current);restartTimerRef.current=null;}
 },[]);
 const startListening=useCallback((continuous:boolean)=>{
  if(recognitionRef.current)return;
  let handle:RecognitionSession|null=null;
  try{
   handle=provider.stt.start({language:preferences.language,continuous,interimResults:true},{
    onResult:result=>{
     setInterimTranscript(result.interimText);
     if(!result.finalText.trim())return;
     const live=sessionRef.current.live;
     setInterimTranscript("");
     transition({type:"transcript-received"});
     handle?.stop();
     transcriptRef.current(result.finalText.trim(),live);
    },
    onError:error=>{
     if(error==="no-speech"&&sessionRef.current.live)return;
     if(error==="aborted")return;
     recognitionRef.current=null;
     handle?.abort();
     transition({type:"error",message:"Speech recognition failed: "+error});
     notifyRef.current(error==="not-allowed"||error==="service-not-allowed"
       ?"Microphone permission was denied. Allow microphone access and try again."
       :"Speech recognition error: "+error);
    },
    onEnd:()=>{
     if(recognitionRef.current===handle)recognitionRef.current=null;
     if(sessionRef.current.live&&sessionRef.current.phase==="listening"){
      clearRestartTimer();
      restartTimerRef.current=window.setTimeout(()=>{
       restartTimerRef.current=null;
       if(sessionRef.current.live&&sessionRef.current.phase==="listening"&&!recognitionRef.current)startListening(true);
      },300);
     }else transition({type:"recognition-ended"});
    }
   });
   recognitionRef.current=handle;
  }catch(error){
   const message=error instanceof Error?error.message:"Unable to start speech recognition.";
   transition({type:"error",message});notifyRef.current(message);
  }
 },[provider,preferences.language,transition,clearRestartTimer]);
 const startLive=useCallback(()=>{
  if(!provider.stt.isSupported()){
   transition({type:"unsupported",message:"Speech recognition is not supported by this browser."});
   notifyRef.current("Speech recognition is not supported by this browser.");return;
  }
  if(sessionRef.current.live)return;
  clearRestartTimer();transition({type:"live-started"});startListening(true);
 },[provider,transition,clearRestartTimer,startListening]);
 const stopLive=useCallback(()=>{
  clearRestartTimer();const recognition=recognitionRef.current;recognitionRef.current=null;
  recognition?.abort();provider.tts.cancel();setInterimTranscript("");transition({type:"stopped"});
 },[provider,transition,clearRestartTimer]);
 const startPushToTalk=useCallback(()=>{
  if(sessionRef.current.live)return;
  if(sessionRef.current.phase==="listening"){
   const recognition=recognitionRef.current;recognitionRef.current=null;recognition?.stop();
   setInterimTranscript("");transition({type:"stopped"});return;
  }
  if(!provider.stt.isSupported()){
   transition({type:"unsupported",message:"Speech recognition is not supported by this browser."});
   notifyRef.current("Speech recognition is not supported by this browser.");return;
  }
  transition({type:"push-to-talk-started"});startListening(false);
 },[provider,transition,startListening]);
 const resume=useCallback(()=>{
  if(sessionRef.current.live&&!recognitionRef.current&&sessionRef.current.phase!=="speaking")startListening(true);
 },[startListening]);
 const speak=useCallback((text:string):boolean=>{
  if(!provider.tts.isSupported()){notifyRef.current("Text-to-speech is not available in this browser.");return false;}
  if(!text.trim())return false;
  const recognition=recognitionRef.current;
  if(sessionRef.current.live&&recognition){recognitionRef.current=null;recognition.stop();}
  try{
   const playback=provider.tts.speak(text,{language:preferences.language,voiceName:preferences.voiceName,rate:preferences.rate},{
    onStart:()=>transition({type:"speaking-started"}),
    onEnd:()=>{transition({type:"speech-finished"});if(sessionRef.current.live)startListening(true);},
    onError:error=>{transition({type:"speech-finished"});if(sessionRef.current.live)startListening(true);else notifyRef.current("Speech playback failed: "+error);}
   });
   return Boolean(playback);
  }catch(error){
   notifyRef.current(error instanceof Error?error.message:"Unable to start speech playback.");
   if(sessionRef.current.live)resume();return false;
  }
 },[provider,preferences.language,preferences.voiceName,preferences.rate,transition,startListening,resume]);
 useEffect(()=>()=>{clearRestartTimer();recognitionRef.current?.abort();provider.tts.cancel();},[provider,clearRestartTimer]);
 return {
  phase:session.phase,liveTalk:session.live,error:session.error,interimTranscript,voices,
  voiceName:preferences.voiceName,setVoiceName,language:preferences.language,setLanguage,
  rate:preferences.rate,setRate,autoSpeak:preferences.autoSpeak,setAutoSpeak,
  recognitionSupported:provider.stt.isSupported(),synthesisSupported:provider.tts.isSupported(),
  providerLabel:provider.label,startLive,stopLive,startPushToTalk,speak,resume,isLive:()=>sessionRef.current.live
 };
}
