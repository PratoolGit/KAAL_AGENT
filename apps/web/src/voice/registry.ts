import {createBrowserVoiceProvider} from "./browser-provider.js";
import type {VoiceProvider,VoiceProviderSummary} from "./types.js";
export type VoiceCapability = "any" | "stt" | "tts";
export class VoiceProviderRegistry {
 private readonly providers=new Map<string,VoiceProvider>();
 register(provider:VoiceProvider){
  const id=provider.id.trim();
  if(!id)throw new Error("Voice provider IDs cannot be empty.");
  if(this.providers.has(id))throw new Error("Voice provider already registered: "+id);
  this.providers.set(id,provider);
 }
 get(id:string){return this.providers.get(id);}
 private supports(provider:VoiceProvider,capability:VoiceCapability){
  if(capability==="stt")return provider.stt.isSupported();
  if(capability==="tts")return provider.tts.isSupported();
  return provider.stt.isSupported()||provider.tts.isSupported();
 }
 /**
  * Returns the preferred provider when it can serve the capability, otherwise the
  * first registered provider that can. The preferred provider is returned even
  * when nothing can serve the capability so the UI can report it honestly.
  */
 resolve(id:string,capability:VoiceCapability="any"){
  const preferred=this.providers.get(id);
  if(preferred&&this.supports(preferred,capability))return preferred;
  for(const provider of this.providers.values()){
   if(this.supports(provider,capability))return provider;
  }
  return preferred??[...this.providers.values()][0];
 }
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
