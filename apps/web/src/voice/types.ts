export type VoicePhase = "idle" | "listening" | "thinking" | "speaking" | "transcribed" | "unsupported";
export interface VoicePreferences { language:string; voiceName:string; rate:number; autoSpeak:boolean; }
export interface VoiceSessionState { phase:VoicePhase; live:boolean; error:string|null; }
export interface RecognitionOptions { language:string; continuous:boolean; interimResults:boolean; }
export interface RecognitionResult { finalText:string; interimText:string; }
export interface RecognitionHandlers { onResult(result:RecognitionResult):void; onError(error:string):void; onEnd():void; }
export interface RecognitionSession { stop():void; abort():void; }
export interface SpeechToTextProvider { readonly id:string; readonly label:string; isSupported():boolean; start(options:RecognitionOptions,handlers:RecognitionHandlers):RecognitionSession; }
export interface SpeechSynthesisOptions { language:string; voiceName:string; rate:number; }
export interface SpeechSynthesisHandlers { onStart():void; onEnd():void; onError(error:string):void; }
export interface SpeechPlayback { cancel():void; }
export interface TextToSpeechProvider {
 readonly id:string; readonly label:string; isSupported():boolean;
 getVoices():SpeechSynthesisVoice[];
 subscribeVoices(listener:(voices:SpeechSynthesisVoice[])=>void):()=>void;
 speak(text:string,options:SpeechSynthesisOptions,handlers:SpeechSynthesisHandlers):SpeechPlayback|null;
 cancel():void;
}
export interface VoiceProvider { readonly id:string; readonly label:string; readonly stt:SpeechToTextProvider; readonly tts:TextToSpeechProvider; }
export interface VoiceProviderSummary { id:string; label:string; sttAvailable:boolean; ttsAvailable:boolean; }
