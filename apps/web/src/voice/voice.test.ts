import {describe,expect,it} from "vitest";
import {DEFAULT_VOICE_PREFERENCES,loadVoicePreferences,normalizeVoicePreferences,saveVoicePreferences,VOICE_PREFERENCES_KEY,type PreferenceStorage} from "./preferences.js";
import {INITIAL_VOICE_SESSION,reduceVoiceSession} from "./session-machine.js";
import type {VoicePreferences,VoiceSessionState} from "./types.js";
class MemoryStorage implements PreferenceStorage{
 private values=new Map<string,string>();
 getItem(key:string){return this.values.get(key)??null;}
 setItem(key:string,value:string){this.values.set(key,value);}
}
describe("voice preferences",()=>{
 it("loads defaults without saved values",()=>expect(loadVoicePreferences(new MemoryStorage())).toEqual(DEFAULT_VOICE_PREFERENCES));
 it("round-trips a valid preference object",()=>{
  const storage=new MemoryStorage();const value:VoicePreferences={language:"hi-IN",voiceName:"Microsoft Ravi",rate:1.15,autoSpeak:true,providerId:"browser",bargeIn:true,microphoneId:"mic-1",speakerId:"spk-1"};
  expect(saveVoicePreferences(value,storage)).toBe(true);expect(storage.getItem(VOICE_PREFERENCES_KEY)).not.toBeNull();
  expect(loadVoicePreferences(storage)).toEqual(value);
 });
 it("migrates the previous individual setting keys",()=>{
  const storage=new MemoryStorage();storage.setItem("kaal-voice-language","hi-IN");storage.setItem("kaal-voice-name","Hindi Voice");
  storage.setItem("kaal-voice-rate","0.9");storage.setItem("kaal-auto-speak","true");
  expect(loadVoicePreferences(storage)).toEqual({...DEFAULT_VOICE_PREFERENCES,language:"hi-IN",voiceName:"Hindi Voice",rate:0.9,autoSpeak:true});
 });
 it("migrates only legacy values that are present",()=>{
  const storage=new MemoryStorage();storage.setItem("kaal-voice-language","it-IT");
  expect(loadVoicePreferences(storage)).toEqual({...DEFAULT_VOICE_PREFERENCES,language:"it-IT"});
 });
 it("normalizes invalid settings",()=>expect(normalizeVoicePreferences({language:"bad language!",voiceName:"x".repeat(200),rate:9,autoSpeak:"yes" as unknown as boolean})).toEqual(DEFAULT_VOICE_PREFERENCES));
 it("validates provider, barge-in, and device preferences",()=>{
  expect(normalizeVoicePreferences({providerId:"not a provider!",bargeIn:"yes" as unknown as boolean,microphoneId:"m".repeat(300),speakerId:"spk-1"})).toEqual({...DEFAULT_VOICE_PREFERENCES,speakerId:"spk-1"});
  expect(normalizeVoicePreferences({providerId:"streaming-stt",bargeIn:true,microphoneId:"mic-1"}).providerId).toBe("streaming-stt");
 });
 it("falls back safely when browser storage throws",()=>{
  const broken:PreferenceStorage={getItem:()=>{throw new Error("blocked");},setItem:()=>{throw new Error("quota");}};
  expect(loadVoicePreferences(broken)).toEqual(DEFAULT_VOICE_PREFERENCES);expect(saveVoicePreferences(DEFAULT_VOICE_PREFERENCES,broken)).toBe(false);
 });
});
describe("voice session state machine",()=>{
 const apply=(state:VoiceSessionState,...events:Parameters<typeof reduceVoiceSession>[1][])=>events.reduce(reduceVoiceSession,state);
 it("runs a live listen-think-speak-listen cycle",()=>{
  expect(apply({...INITIAL_VOICE_SESSION},{type:"live-started"},{type:"transcript-received"},{type:"speaking-started"},{type:"speech-finished"}))
   .toEqual({phase:"listening",live:true,error:null});
 });
 it("keeps push-to-talk transcripts for user review",()=>{
  expect(apply({...INITIAL_VOICE_SESSION},{type:"push-to-talk-started"},{type:"transcript-received"},{type:"recognition-ended"}))
   .toEqual({phase:"transcribed",live:false,error:null});
 });
 it("stops live mode and clears errors",()=>{
  expect(apply({phase:"listening",live:true,error:null},{type:"error",message:"microphone denied"},{type:"stopped"}))
   .toEqual({phase:"idle",live:false,error:null});
 });
 it("returns to listening on barge-in and cancels a turn",()=>{
  expect(reduceVoiceSession({phase:"speaking",live:true,error:null},{type:"barge-in"})).toEqual({phase:"listening",live:true,error:null});
  expect(reduceVoiceSession({phase:"thinking",live:true,error:null},{type:"turn-cancelled"})).toEqual({phase:"listening",live:true,error:null});
  expect(reduceVoiceSession({phase:"thinking",live:false,error:null},{type:"turn-cancelled"})).toEqual({phase:"idle",live:false,error:null});
 });
 it("marks unsupported providers and failed sessions",()=>{
  const unsupported=reduceVoiceSession({...INITIAL_VOICE_SESSION},{type:"unsupported",message:"not available"});
  expect(unsupported.phase).toBe("unsupported");
  expect(reduceVoiceSession(unsupported,{type:"error",message:"permission denied"})).toEqual({phase:"idle",live:false,error:"permission denied"});
 });
});
