import {createBrowserVoiceProvider} from "./browser-provider.js";
import type {VoiceProvider,VoiceProviderSummary} from "./types.js";
export class VoiceProviderRegistry {
 private readonly providers=new Map<string,VoiceProvider>();
 register(provider:VoiceProvider){
  const id=provider.id.trim();
  if(!id)throw new Error("Voice provider IDs cannot be empty.");
  if(this.providers.has(id))throw new Error("Voice provider already registered: "+id);
  this.providers.set(id,provider);
 }
 get(id:string){return this.providers.get(id);}
 list():VoiceProviderSummary[]{
  return [...this.providers.values()].map(p=>({
   id:p.id,label:p.label,
   sttAvailable:p.stt.isSupported(),ttsAvailable:p.tts.isSupported(),
   streamingStt:"streaming" in p.stt,streamingTts:"streaming" in p.tts
  }));
 }
}
let defaultRegistry:VoiceProviderRegistry|null=null;
export function getVoiceProviderRegistry(){
 if(!defaultRegistry){defaultRegistry=new VoiceProviderRegistry();defaultRegistry.register(createBrowserVoiceProvider());}
 return defaultRegistry;
}
