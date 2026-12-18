import {useCallback,useEffect,useMemo,useRef,useState} from "react";
import {createMicrophoneMonitor,listAudioDevices,requestMicrophoneAccess,type MicrophoneMonitor} from "./audio.js";
import {createVoiceTurnController,type VoiceTurnController} from "./conversation.js";
import {listNativeAudioDevices} from "./desktop-devices.js";
import {loadVoicePreferences,saveVoicePreferences} from "./preferences.js";
import {getVoiceProviderRegistry} from "./registry.js";
import {INITIAL_VOICE_SESSION,reduceVoiceSession} from "./session-machine.js";
import type {VoiceSessionEvent} from "./session-machine.js";
import {createTranscriptAssembler} from "./streaming.js";
import type {VoiceDeviceList,VoicePreferences,VoiceProviderSummary,VoiceSessionState,RecognitionSession} from "./types.js";
export type {VoicePhase} from "./types.js";

export type VoicePermission="unknown"|"granted"|"denied";
export interface VoiceTurnOptions {
 /** Assistant request used for live turns. Without it, live transcripts fall back to onTranscript. */
 request?(text:string,signal:AbortSignal):Promise<string>;
 timeoutMs?:number;
 maxAttempts?:number;
}

const EMPTY_DEVICES:VoiceDeviceList={inputs:[],outputs:[],labelsAvailable:false};

export function useVoiceControls(
 onTranscript:(text:string,live:boolean)=>void,
 notify:(message:string)=>void,
 turn:VoiceTurnOptions={}
){
 const registry=useMemo(()=>getVoiceProviderRegistry(),[]);
 const [session,setSession]=useState<VoiceSessionState>(()=>({...INITIAL_VOICE_SESSION}));
 const sessionRef=useRef(session);
 const [preferences,setPreferences]=useState<VoicePreferences>(()=>loadVoicePreferences());
 const sttProvider=useMemo(()=>registry.resolve(preferences.providerId,"stt")??null,[registry,preferences.providerId]);
 const ttsProvider=useMemo(()=>registry.resolve(preferences.providerId,"tts")??null,[registry,preferences.providerId]);
 if(!sttProvider||!ttsProvider)throw new Error("No voice provider is registered.");
 const providers=useMemo<VoiceProviderSummary[]>(()=>registry.list(),[registry]);
 const [voices,setVoices]=useState<SpeechSynthesisVoice[]>(()=>ttsProvider.tts.getVoices());
 const [interimTranscript,setInterimTranscript]=useState("");
 const [finalTranscript,setFinalTranscript]=useState("");
 const [permission,setPermission]=useState<VoicePermission>("unknown");
 const [devices,setDevices]=useState<VoiceDeviceList>(EMPTY_DEVICES);
 const [nativeDevices,setNativeDevices]=useState<VoiceDeviceList|null>(null);
 const [nativeAudioHost,setNativeAudioHost]=useState("");
 const recognitionRef=useRef<RecognitionSession|null>(null);
 const restartTimerRef=useRef<number|null>(null);
 const bargeTimerRef=useRef<number|null>(null);
 const monitorRef=useRef<MicrophoneMonitor|null>(null);
 const speechTokenRef=useRef(0);
 const resolveSpeechRef=useRef<(()=>void)|null>(null);
 const utteranceRef=useRef(createTranscriptAssembler());
 const transcriptRef=useRef(onTranscript),notifyRef=useRef(notify);
 transcriptRef.current=onTranscript;notifyRef.current=notify;
 const requestRef=useRef(turn.request);
 requestRef.current=turn.request;
 const startListeningRef=useRef<(continuous:boolean)=>void>(()=>undefined);
 const transitionRef=useRef<(event:VoiceSessionEvent)=>void>(()=>undefined);
 const speakAsyncRef=useRef<(text:string)=>Promise<void>>(async()=>undefined);
 const cancelSpeechRef=useRef<()=>void>(()=>undefined);
 const controllerRef=useRef<VoiceTurnController|null>(null);

 if(!controllerRef.current){
  controllerRef.current=createVoiceTurnController({
   send:(text,signal)=>{
    const request=requestRef.current;
    return request?request(text,signal):Promise.reject(new Error("Live voice turns are not connected to the assistant API."));
   },
   speak:text=>speakAsyncRef.current(text),
   stopSpeaking:()=>cancelSpeechRef.current(),
   onPhase:phase=>{if(phase==="sending")transitionRef.current({type:"request-started"});},
   onError:error=>{
    notifyRef.current(error.message);
    if(sessionRef.current.live){transitionRef.current({type:"turn-cancelled"});startListeningRef.current(true);}
    else transitionRef.current({type:"error",message:error.message});
   },
   ...(turn.timeoutMs?{timeoutMs:turn.timeoutMs}:{}),
   ...(turn.maxAttempts?{maxAttempts:turn.maxAttempts}:{})
  });
 }

 const transition=useCallback((event:VoiceSessionEvent)=>{
  const next=reduceVoiceSession(sessionRef.current,event);sessionRef.current=next;setSession(next);
 },[]);
 transitionRef.current=transition;

 useEffect(()=>{setVoices(ttsProvider.tts.getVoices());return ttsProvider.tts.subscribeVoices(setVoices);},[ttsProvider]);
 useEffect(()=>{saveVoicePreferences(preferences);},[preferences]);
 const refreshDevices=useCallback(async()=>{
  const browserDevices=listAudioDevices();
  const native=await listNativeAudioDevices();
  setNativeDevices(native?.devices??null);
  setNativeAudioHost(native?.host??"");
  setDevices(await browserDevices);
 },[]);
 useEffect(()=>{void refreshDevices();},[refreshDevices]);

 const updatePreference=useCallback(<K extends keyof VoicePreferences>(key:K,value:VoicePreferences[K])=>{
  setPreferences(current=>({...current,[key]:value}));
 },[]);
 const clearRestartTimer=useCallback(()=>{
  if(restartTimerRef.current!==null){window.clearTimeout(restartTimerRef.current);restartTimerRef.current=null;}
 },[]);
 const stopBargeMonitor=useCallback(()=>{
  if(bargeTimerRef.current!==null){window.clearTimeout(bargeTimerRef.current);bargeTimerRef.current=null;}
  monitorRef.current?.stop();monitorRef.current=null;
 },[]);

 const startListening=useCallback((continuous:boolean)=>{
  if(recognitionRef.current)return;
  let handle:RecognitionSession|null=null;
  try{
   handle=sttProvider.stt.start({language:preferences.language,continuous,interimResults:true},{
    onResult:result=>{
     let snapshot=utteranceRef.current.snapshot();
     if(result.finalText.trim())snapshot=utteranceRef.current.push({text:result.finalText,final:true});
     if(result.interimText.trim())snapshot=utteranceRef.current.push({text:result.interimText,final:false});
     setInterimTranscript(snapshot.interimText);
     if(!result.finalText.trim())return;
     const utterance=snapshot.finalText.trim();
     utteranceRef.current.reset();
     setInterimTranscript("");
     if(!utterance)return;
     setFinalTranscript(utterance);
     setPermission("granted");
     const live=sessionRef.current.live;
     transition({type:"transcript-received"});
     handle?.stop();
     if(live&&requestRef.current)void controllerRef.current?.submit(utterance);
     else transcriptRef.current(utterance,live);
    },
    onError:error=>{
     if(error==="no-speech"&&sessionRef.current.live)return;
     if(error==="aborted")return;
     recognitionRef.current=null;
     handle?.abort();
     if(error==="not-allowed"||error==="service-not-allowed")setPermission("denied");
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
       if(sessionRef.current.live&&sessionRef.current.phase==="listening"&&!recognitionRef.current)startListeningRef.current(true);
      },300);
     }else transition({type:"recognition-ended"});
    }
   });
   recognitionRef.current=handle;
  }catch(error){
   const message=error instanceof Error?error.message:"Unable to start speech recognition.";
   transition({type:"error",message});notifyRef.current(message);
  }
 },[sttProvider,preferences.language,transition,clearRestartTimer]);
 startListeningRef.current=startListening;

 const startBargeMonitor=useCallback((token:number)=>{
  if(!preferences.bargeIn||typeof window==="undefined")return;
  stopBargeMonitor();
  // Wait out the first moments of playback so the start of KAAL's own voice is not
  // mistaken for an interruption; echo cancellation covers most of the rest.
  bargeTimerRef.current=window.setTimeout(()=>{
   bargeTimerRef.current=null;
   if(token!==speechTokenRef.current)return;
   const monitor=createMicrophoneMonitor({
    threshold:0.05,minSpeechFrames:8,hangoverFrames:8,
    ...(preferences.microphoneId?{deviceId:preferences.microphoneId}:{}),
    onSpeechStart:()=>{
     if(token!==speechTokenRef.current)return;
     speechTokenRef.current+=1;
     ttsProvider.tts.cancel();
     resolveSpeechRef.current?.();
     stopBargeMonitor();
     setPermission("granted");
     transition({type:"barge-in"});
     notifyRef.current("Interrupted. Listening again.");
     if(sessionRef.current.live)startListening(true);
    }
   });
   monitorRef.current=monitor;
   void monitor.start().then(started=>{
    if(!started){
     monitorRef.current=null;
     notifyRef.current("Barge-in needs microphone access, so it was turned off.");
     updatePreference("bargeIn",false);
    }
   });
  },700);
 },[preferences.bargeIn,preferences.microphoneId,ttsProvider,stopBargeMonitor,transition,startListening,updatePreference]);

 const cancelSpeech=useCallback(()=>{
  speechTokenRef.current+=1;
  resolveSpeechRef.current?.();
  stopBargeMonitor();
  ttsProvider.tts.cancel();
 },[ttsProvider,stopBargeMonitor]);
 cancelSpeechRef.current=cancelSpeech;

 const speakAsync=useCallback((text:string):Promise<void>=>{
  return new Promise<void>(resolve=>{
   if(!ttsProvider.tts.isSupported()||!text.trim()){
    if(sessionRef.current.live)transition({type:"speech-finished"});
    resolve();return;
   }
   const token=speechTokenRef.current+1;
   speechTokenRef.current=token;
   const finish=()=>{if(resolveSpeechRef.current===finish)resolveSpeechRef.current=null;resolve();};
   resolveSpeechRef.current=finish;
   stopBargeMonitor();
   if(sessionRef.current.live&&recognitionRef.current){
    const recognition=recognitionRef.current;recognitionRef.current=null;recognition.stop();
   }
   try{
    const playback=ttsProvider.tts.speak(text,{language:preferences.language,voiceName:preferences.voiceName,rate:preferences.rate},{
     onStart:()=>{if(token!==speechTokenRef.current)return;transition({type:"speaking-started"});startBargeMonitor(token);},
     onEnd:()=>{
      if(token!==speechTokenRef.current)return;
      stopBargeMonitor();transition({type:"speech-finished"});
      if(sessionRef.current.live)startListening(true);
      finish();
     },
     onError:error=>{
      if(token!==speechTokenRef.current)return;
      stopBargeMonitor();transition({type:"speech-finished"});
      if(sessionRef.current.live)startListening(true);else notifyRef.current("Speech playback failed: "+error);
      finish();
     }
    });
    if(!playback){if(sessionRef.current.live)transition({type:"speech-finished"});finish();}
   }catch(error){
    if(sessionRef.current.live)transition({type:"speech-finished"});
    finish();
    notifyRef.current(error instanceof Error?error.message:"Unable to start speech playback.");
    if(sessionRef.current.live)startListening(true);
   }
  });
 },[ttsProvider,preferences.language,preferences.voiceName,preferences.rate,transition,startListening,startBargeMonitor,stopBargeMonitor]);
 speakAsyncRef.current=speakAsync;

 const speak=useCallback((text:string):boolean=>{
  if(!ttsProvider.tts.isSupported()){notifyRef.current("Text-to-speech is not available in this browser.");return false;}
  if(!text.trim())return false;
  void speakAsync(text);
  return true;
 },[ttsProvider,speakAsync]);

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
 const setBargeIn=useCallback((value:boolean)=>{
  if(!value)stopBargeMonitor();
  updatePreference("bargeIn",value);
 },[stopBargeMonitor,updatePreference]);
 const setMicrophoneId=useCallback((value:string)=>updatePreference("microphoneId",value.slice(0,200)),[updatePreference]);
 const setSpeakerId=useCallback((value:string)=>updatePreference("speakerId",value.slice(0,200)),[updatePreference]);
 const setProviderId=useCallback((id:string)=>{
  if(!registry.get(id)||id===preferences.providerId)return;
  clearRestartTimer();
  const recognition=recognitionRef.current;recognitionRef.current=null;recognition?.abort();
  cancelSpeech();
  transition({type:"stopped"});
  updatePreference("providerId",id);
 },[registry,preferences.providerId,clearRestartTimer,cancelSpeech,transition,updatePreference]);

 const startLive=useCallback(()=>{
  if(!sttProvider.stt.isSupported()){
   transition({type:"unsupported",message:"Speech recognition is not supported by this browser."});
   notifyRef.current("Speech recognition is not supported by this browser.");return;
  }
  if(sessionRef.current.live)return;
  clearRestartTimer();utteranceRef.current.reset();setInterimTranscript("");setFinalTranscript("");
  transition({type:"live-started"});startListening(true);
 },[sttProvider,transition,clearRestartTimer,startListening]);
 const stopLive=useCallback(()=>{
  clearRestartTimer();stopBargeMonitor();
  const recognition=recognitionRef.current;recognitionRef.current=null;
  recognition?.abort();
  cancelSpeech();
  controllerRef.current?.cancel();
  utteranceRef.current.reset();setInterimTranscript("");setFinalTranscript("");
  transition({type:"stopped"});
 },[clearRestartTimer,stopBargeMonitor,cancelSpeech,transition]);
 const startPushToTalk=useCallback(()=>{
  if(sessionRef.current.live)return;
  if(sessionRef.current.phase==="listening"){
   const recognition=recognitionRef.current;recognitionRef.current=null;recognition?.stop();
   setInterimTranscript("");transition({type:"stopped"});return;
  }
  if(!sttProvider.stt.isSupported()){
   transition({type:"unsupported",message:"Speech recognition is not supported by this browser."});
   notifyRef.current("Speech recognition is not supported by this browser.");return;
  }
  utteranceRef.current.reset();setFinalTranscript("");
  transition({type:"push-to-talk-started"});startListening(false);
 },[sttProvider,transition,startListening]);
 const resume=useCallback(()=>{
  if(sessionRef.current.live&&!recognitionRef.current&&sessionRef.current.phase!=="speaking")startListening(true);
 },[startListening]);
 const stopSpeaking=useCallback(()=>{
  cancelSpeech();
  transition({type:"turn-cancelled"});
  if(sessionRef.current.live)startListening(true);
 },[cancelSpeech,transition,startListening]);
 const cancelTurn=useCallback(()=>{
  controllerRef.current?.cancel();
  cancelSpeech();
  transition({type:"turn-cancelled"});
  if(sessionRef.current.live)startListening(true);
 },[cancelSpeech,transition,startListening]);
 const dismissError=useCallback(()=>{
  transition({type:"turn-cancelled"});
  if(sessionRef.current.live)startListening(true);
 },[transition,startListening]);
 const requestMicrophone=useCallback(async()=>{
  const media=typeof navigator!=="undefined"?navigator.mediaDevices:undefined;
  const granted=await requestMicrophoneAccess(media,preferences.microphoneId||undefined);
  setPermission(granted?"granted":"denied");
  if(granted)await refreshDevices();
  return granted;
 },[preferences.microphoneId,refreshDevices]);

 useEffect(()=>()=>{
  monitorRef.current?.stop();
  resolveSpeechRef.current?.();
  controllerRef.current?.dispose();
 },[]);

 useEffect(()=>()=>{
  if(restartTimerRef.current!==null)window.clearTimeout(restartTimerRef.current);
  if(bargeTimerRef.current!==null)window.clearTimeout(bargeTimerRef.current);
  recognitionRef.current?.abort();
  ttsProvider.tts.cancel();
 },[ttsProvider]);

 const microphoneSelectable=typeof navigator!=="undefined"&&Boolean(navigator.mediaDevices?.getUserMedia);
 const speakerSelectable=false;

 return {
  phase:session.phase,liveTalk:session.live,error:session.error,interimTranscript,finalTranscript,voices,providers,
  voiceName:preferences.voiceName,setVoiceName,language:preferences.language,setLanguage,
  rate:preferences.rate,setRate,autoSpeak:preferences.autoSpeak,setAutoSpeak,
  providerId:preferences.providerId,setProviderId,bargeIn:preferences.bargeIn,setBargeIn,
  microphoneId:preferences.microphoneId,setMicrophoneId,speakerId:preferences.speakerId,setSpeakerId,
  devices,nativeDevices,nativeAudioHost,refreshDevices,requestMicrophone,permission,microphoneSelectable,speakerSelectable,
  recognitionSupported:sttProvider.stt.isSupported(),synthesisSupported:ttsProvider.tts.isSupported(),
  providerLabel:ttsProvider.label,sttProviderLabel:sttProvider.label,ttsProviderLabel:ttsProvider.label,
  providerFallback:sttProvider.id!==preferences.providerId||ttsProvider.id!==preferences.providerId,
  startLive,stopLive,startPushToTalk,speak,stopSpeaking,cancelTurn,dismissError,resume,
  isLive:()=>sessionRef.current.live
 };
}
