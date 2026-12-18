import type {VoicePreferences} from "./types.js";
export const VOICE_PREFERENCES_KEY="kaal-voice-preferences";
const LEGACY_KEYS={language:"kaal-voice-language",voiceName:"kaal-voice-name",rate:"kaal-voice-rate",autoSpeak:"kaal-auto-speak"} as const;
export const DEFAULT_VOICE_PREFERENCES:Readonly<VoicePreferences>=Object.freeze({
 language:"en-IN",voiceName:"",rate:1,autoSpeak:false,
 providerId:"browser",bargeIn:false,microphoneId:"",speakerId:""
});
export interface PreferenceStorage {getItem(key:string):string|null;setItem(key:string,value:string):void;}
function browserStorage():PreferenceStorage|undefined{try{return typeof localStorage==="undefined"?undefined:localStorage;}catch{return undefined;}}
function validLanguage(value:unknown):value is string{return typeof value==="string"&&value.length<=35&&/^[a-z]{2,3}(?:-[a-z0-9]{2,8})*$/i.test(value);}
function validIdentifier(value:unknown,maxLength=200):value is string{return typeof value==="string"&&value.length<=maxLength;}
function validProviderId(value:unknown):value is string{return typeof value==="string"&&value.length<=40&&/^[a-z0-9][a-z0-9-]*$/i.test(value);}
export function normalizeVoicePreferences(value:Partial<VoicePreferences>|null|undefined):VoicePreferences{
 const source=value??{};
 return {
  language:validLanguage(source.language)?source.language:DEFAULT_VOICE_PREFERENCES.language,
  voiceName:typeof source.voiceName==="string"&&source.voiceName.length<=160?source.voiceName:"",
  rate:typeof source.rate==="number"&&Number.isFinite(source.rate)&&source.rate>=0.7&&source.rate<=1.4?source.rate:1,
  autoSpeak:typeof source.autoSpeak==="boolean"?source.autoSpeak:false,
  providerId:validProviderId(source.providerId)?source.providerId:DEFAULT_VOICE_PREFERENCES.providerId,
  bargeIn:typeof source.bargeIn==="boolean"?source.bargeIn:false,
  microphoneId:validIdentifier(source.microphoneId)?source.microphoneId:"",
  speakerId:validIdentifier(source.speakerId)?source.speakerId:""
 };
}
export function loadVoicePreferences(storage:PreferenceStorage|undefined=browserStorage()):VoicePreferences{
 if(!storage)return {...DEFAULT_VOICE_PREFERENCES};
 try{
  const raw=storage.getItem(VOICE_PREFERENCES_KEY);
  if(raw){const value:unknown=JSON.parse(raw);if(value&&typeof value==="object")return normalizeVoicePreferences(value as Partial<VoicePreferences>);}
  const legacy:Partial<VoicePreferences>={autoSpeak:storage.getItem(LEGACY_KEYS.autoSpeak)==="true"};
  const language=storage.getItem(LEGACY_KEYS.language);
  if(language!==null)legacy.language=language;
  const voiceName=storage.getItem(LEGACY_KEYS.voiceName);
  if(voiceName!==null)legacy.voiceName=voiceName;
  const rawRate=storage.getItem(LEGACY_KEYS.rate);
  const rate=rawRate===null?Number.NaN:Number(rawRate);
  if(Number.isFinite(rate)&&rate>0)legacy.rate=rate;
  return normalizeVoicePreferences(legacy);
 }catch{return {...DEFAULT_VOICE_PREFERENCES};}
}
export function saveVoicePreferences(preferences:VoicePreferences,storage:PreferenceStorage|undefined=browserStorage()):boolean{
 if(!storage)return false;
 try{storage.setItem(VOICE_PREFERENCES_KEY,JSON.stringify(normalizeVoicePreferences(preferences)));return true;}catch{return false;}
}
