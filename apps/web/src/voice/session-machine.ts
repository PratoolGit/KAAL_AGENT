import type {VoicePhase,VoiceSessionState} from "./types.js";
export type VoiceSessionEvent=
 |{type:"live-started"}|{type:"push-to-talk-started"}|{type:"transcript-received"}|{type:"request-started"}
 |{type:"speaking-started"}|{type:"speech-finished"}|{type:"recognition-ended"}|{type:"stopped"}
 |{type:"barge-in"}|{type:"turn-cancelled"}
 |{type:"unsupported";message:string}|{type:"error";message:string};
export const INITIAL_VOICE_SESSION:Readonly<VoiceSessionState>=Object.freeze({phase:"idle",live:false,error:null});
export function reduceVoiceSession(state:VoiceSessionState,event:VoiceSessionEvent):VoiceSessionState{
 switch(event.type){
  case "live-started":return {phase:"listening",live:true,error:null};
  case "push-to-talk-started":return {phase:"listening",live:false,error:null};
  case "transcript-received":return {...state,phase:state.live?"thinking":"transcribed",error:null};
  case "request-started":return {...state,phase:"thinking",error:null};
  case "speaking-started":return {...state,phase:"speaking",error:null};
  case "speech-finished":return {...state,phase:state.live?"listening":"idle"};
  case "recognition-ended":return state.phase==="listening"?{...state,phase:"idle"}:state;
  case "barge-in":return {...state,phase:"listening",error:null};
  case "turn-cancelled":return {...state,phase:state.live?"listening":"idle",error:null};
  case "stopped":return {phase:"idle",live:false,error:null};
  case "unsupported":return {phase:"unsupported",live:false,error:event.message};
  case "error":return {phase:"idle",live:false,error:event.message};
  default:{const exhaustive:never=event;return exhaustive;}
 }
}
export function isVoicePhase(value:string):value is VoicePhase{return ["idle","listening","thinking","speaking","transcribed","unsupported"].includes(value);}
