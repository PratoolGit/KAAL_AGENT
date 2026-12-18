export type VoicePhase = "idle" | "listening" | "thinking" | "speaking" | "transcribed" | "unsupported";
export type VoiceErrorCode = "permission-denied" | "unsupported" | "network" | "timeout" | "provider-error" | "cancelled";
export interface VoiceError { code:VoiceErrorCode; message:string; }
export interface VoicePreferences {
 language:string; voiceName:string; rate:number; autoSpeak:boolean;
 providerId:string; bargeIn:boolean; microphoneId:string; speakerId:string;
}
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
export interface StreamingRecognitionOptions { language:string; sampleRate?:number; }
export interface StreamingRecognitionHandlers {
 onPartial(text:string):void; onFinal(text:string):void; onError(error:VoiceError):void; onEnd():void;
}
export interface StreamingRecognitionSession { stop():void; abort():void; }
/** Extension contract for a real-time provider that pushes partial and final transcripts over a socket. */
export interface StreamingSpeechToTextProvider extends SpeechToTextProvider {
 readonly streaming:true;
 startStream(options:StreamingRecognitionOptions,handlers:StreamingRecognitionHandlers):StreamingRecognitionSession;
}
/** Extension contract for a provider that accepts incremental text and plays audio as segments arrive. */
export interface StreamingTextToSpeechProvider extends TextToSpeechProvider {
 readonly streaming:true;
 enqueue(text:string,options:SpeechSynthesisOptions):void;
 flush():void;
}
export interface VoiceProvider { readonly id:string; readonly label:string; readonly stt:SpeechToTextProvider; readonly tts:TextToSpeechProvider; }
export interface VoiceProviderSummary {
 id:string; label:string; sttAvailable:boolean; ttsAvailable:boolean; streamingStt:boolean; streamingTts:boolean;
}
export interface AudioDeviceInfo { deviceId:string; label:string; kind:"audioinput"|"audiooutput"; }
export interface VoiceDeviceList { inputs:AudioDeviceInfo[]; outputs:AudioDeviceInfo[]; labelsAvailable:boolean; }
